//! Umodo's windows: what the user and the apps want, and what comes of it.

use crate::apps::Apps;
use crate::keys::{self, Hot, Leads};
use crate::layout::*;
use crate::model::*;
use egui::{Context, Event, Key, Modifiers, Pos2, Rect, Ui, Vec2, pos2};
use metalcore::Theme;
use serde_json::{Value, json};
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::Arc;
use tmec::grips::Hand;
use tmec::{Id, Op, Target, Tiling};
use umodo_formats::types::work;
use umodo_host::*;

/// What the shell needs from the rest of Umodo.
pub trait Desk: Send + Sync {
    /// Hotkeys in addition to those that the apps come with, or in place of them.
    fn hotkeys(&self, from_apps: Vec<Hot>) -> Vec<Hot> {
        from_apps
    }
    /// Something that no app does by itself: opening a file, running a doo.
    fn run(&self, _what: &str, _args: &Value, _from: Option<Area>) -> Result<Value, String> {
        Err("There is nothing that does this".into())
    }
    /// The workspaces that were saved: "window", "app/explorer", "inner/explorer"…
    fn saved(&self, _what: &str) -> Vec<String> {
        vec![]
    }
    fn save(&self, _what: &str, _name: &str, _work: &work::Work) -> Result<(), String> {
        Ok(())
    }
    fn load(&self, _what: &str, _name: &str) -> Option<work::Work> {
        None
    }
    /// The contexts that hold outside of the apps.
    fn contexts(&self) -> Vec<String> {
        vec![]
    }
    fn setting(&self, _name: &str) -> Value {
        Value::Null
    }
    /// What the cheat sheet of an app shows, with those of whose areas it shows some: the hotkeys as they were changed. None:
    /// those that the apps come with.
    fn sheet(&self, _apps: &[String]) -> Option<Vec<crate::sheet::Line>> {
        None
    }
    /// Keeps something of the windows for the next time, on this computer.
    fn remember(&self, _what: &str, _value: &Value) {}
    fn remembered(&self, _what: &str) -> Value {
        Value::Null
    }
    /// Where the mouse is on the screens, what of its screen isn't covered by bars (left, top, right, bottom), and how many
    /// pixels a point has there. None if this system doesn't say.
    fn mouse(&self) -> Option<((i32, i32), [i32; 4], f32)> {
        None
    }
    /// The versions of an app, or of Umodo itself (""), that are beside each other.
    fn versions(&self, _app: &str) -> Versions {
        Versions::default()
    }
    /// Goes on with another one of them.
    fn switch(&self, _app: &str, _version: &str) {}
    /// What packages add to a place of the windows, such as [`BESIDE_SAVED`], in their order.
    fn added(&self, _to: &str) -> Vec<Added> {
        vec![]
    }
    /// Somebody is in this area of a window now, and these contexts hold there. None: in another program.
    fn here(&self, _at: Option<(&str, &BTreeSet<String>)>) {}
    /// An app has stopped by itself.
    fn gone(&self, _app: &str) {}
    /// A command of an app that somebody else does for it, so that it doesn't have to run. False: the app gets it.
    fn hand_over(&self, _app: &str, _command: &str, _args: &Args) -> bool {
        false
    }
}

/// A place that packages can add buttons to: at the top of a window, right of the button for saved workspaces.
pub const BESIDE_SAVED: &str = "umodo:saved-workspaces";

/// A button that a package adds to a place of the windows.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Added {
    /// Whose it is, and which one of its: "tidy-tabs/0".
    pub id: String,
    pub icon: String,
    pub title: String,
    pub about: String,
    /// What it runs, as [`Desk::run`] takes it.
    pub does: Value,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Versions {
    /// The one that runs.
    pub now: String,
    /// The oldest first.
    pub all: Vec<String>,
}

impl Versions {
    /// There is something to choose.
    pub fn several(&self) -> bool {
        self.all.len() > 1
    }

    /// The newest, if that isn't the one that runs.
    pub fn newer(&self) -> Option<&str> {
        self.all.last().map(String::as_str).filter(|v| self.several() && *v != self.now)
    }
}

pub struct NoDesk;
impl Desk for NoDesk {}

/// A line about something that happened.
#[derive(Clone, Debug)]
pub struct Toast {
    pub icon: String,
    pub text: String,
    pub undo: Option<(String, String, Args)>,
    /// Other buttons: what stands on each, and the app, the command and what it gets.
    pub buttons: Vec<(String, String, String, Args)>,
    /// What it asks about: there is one question at a time about the same thing. Empty: about nothing that goes on.
    pub about: String,
    pub until: f64,
    pub n: u64,
}

/// A line of an app over the windows of all programs.
#[derive(Clone, Debug)]
pub struct Noted {
    pub app: String,
    pub note: Note,
    pub n: u64,
}

/// The window that a pop-up was opened from, and the apps it goes with: if that one was a pop-up too, its own.
#[derive(Clone, Debug, Default)]
struct Came {
    win: Win,
    apps: BTreeSet<String>,
}

/// What the mouse carries.
#[derive(Clone, Debug, PartialEq)]
pub enum Carry {
    Load(Load),
    App { win: Win, work: usize, group: Id, n: usize },
    Inner { win: Win, work: usize, slot: Id, n: usize },
    Section { win: Win, group: Id, slot: Option<Id>, name: String },
    /// The end of a link that goes out from an area.
    Link { win: Win, area: Area },
}

/// What whoever runs the shell has to do to the windows of the system.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Ask {
    Minimize(Win),
    Maximize(Win),
    /// The mouse moves the window from now on.
    Drag(Win),
    Full(Win),
    Front(Win),
    /// All windows are closed.
    Quit,
    /// The program ends, whatever is open.
    End,
}

/// A key that leads others and does its own job when it is let go.
#[derive(Clone, Copy, Debug)]
struct Lead {
    key: Key,
    physical: Option<Key>,
    since: f64,
    used: bool,
}

/// What a window remembers from frame to frame.
#[derive(Default)]
pub struct Live {
    pub geo: Geo,
    /// What the shell has on top of the apps.
    pub covers: Vec<Rect>,
    pub at: Option<Pos2>,
    /// The inner area under the mouse.
    pub over: Option<Id>,
    /// Who has the mouse while a button is down: an app, or the shell ("").
    grab: Option<String>,
    /// The apps that know where the mouse is.
    seen: BTreeSet<String>,
    /// The part of an app in a box that has the keyboard.
    pub guest: Option<crate::guests::Key>,
    /// The one that has the mouse while a button is down.
    guest_grab: Option<String>,
    /// When a key was pressed last.
    wrote: f64,
    leads: Vec<Lead>,
    pub held: Leads,
    /// A key was pressed while the right button was down: it opens no menu.
    right_used: bool,
    /// A button went down while vkc0 or Esc was held.
    pub(crate) pull: Option<crate::fly::Pull>,
    /// The right button went down where the shell has a say in what moves.
    slide: Option<Slide>,
    /// What an app is told before anything else in the next picture.
    first: Vec<(String, Event)>,
    /// Alt went down while Esc was held, and nothing else since: the sheet of hotkeys opens when it is let go.
    sheet: bool,
    /// The system's own key is held: Shift then belongs to it.
    system: bool,
    /// Of a window over the screen, as its last picture was: what floats above the panels, whether a menu is open, and whether
    /// a field of the windows themselves has the keyboard.
    floats: Vec<Rect>,
    menu: bool,
    typing: bool,
    frame: Option<u64>,
    pub time: f64,
    pub modifiers: Modifiers,
    /// A section that is lit for a moment.
    pub lit: Option<(String, f64)>,
    pub palette: Option<crate::palette::Palette>,
    /// The cheat sheets in it, and the one whose search has the keyboard.
    pub(crate) sheets: BTreeMap<crate::sheet::At, crate::sheet::Sheet>,
    pub(crate) types_in: Option<crate::sheet::At>,
    pub size: Vec2,
}

/// A drag with the right button moves what is under the mouse. What is around that moves instead with Ctrl, or if there is
/// nothing to move in it.
enum Slide {
    /// Over a panel that is longer than its place, with Ctrl.
    Panel { from: Pos2, last: Pos2, on: bool },
    /// In a part of an app in a box: how much of the way it had no use for.
    Box { name: String, host: String, from: Pos2, left: Vec2 },
}

type Later = Box<dyn FnOnce(&mut Shell)>;

pub struct Shell {
    pub apps: Apps,
    pub windows: Vec<Window>,
    pub desk: Arc<dyn Desk>,
    pub live: HashMap<Win, Live>,
    pub toasts: Vec<Toast>,
    /// Lines over the windows of all programs, and whether they can be there. If not, they are toasts.
    pub notes: Vec<Noted>,
    pub has_notes: bool,
    pub carry: Option<Carry>,
    /// What is carried comes from another program: over which window it is, and whether it is let go now.
    outside: Option<(Win, bool)>,
    pub asks: Vec<Ask>,
    pub tip: String,
    /// What the tips bars of apps show in place of the hotkeys.
    pub(crate) tips: BTreeMap<String, TipsBar>,
    /// Windows that lie over the screen.
    pub(crate) over: BTreeMap<Win, Over>,
    /// What was last told of each.
    over_told: BTreeMap<Win, Value>,
    /// Keys and moves of the mouse for them, from their apps.
    pub over_input: Vec<(Win, Vec<egui::Event>)>,
    pub hot: Vec<Hot>,
    /// The window that is used now.
    pub front: Win,
    next_win: Win,
    pub(crate) next_area: Area,
    next_toast: u64,
    pub(crate) later: RefCell<Vec<Later>>,
    /// What is under the pointer takes a finger's drag at once, instead of scrolling.
    pub drags: std::cell::Cell<bool>,
    /// It is used with fingers, and its one window covers the page.
    pub touch: bool,
    /// The areas that apps know of.
    pub(crate) told: BTreeMap<Area, String>,
    /// Tabs that were closed, to open again: app tabs, and inner ones.
    closed: Vec<(Win, Id, AppTab)>,
    closed_inner: Vec<(Id, InnerTab)>,
    /// What is open has changed since it was last saved.
    pub changed: bool,
    /// What the core has just done here changes nothing that can be seen: the windows aren't drawn for it.
    pub unseen: bool,
    /// The edges in a window have moved since it was painted.
    sized: bool,
    look: Look,
    dressed: bool,
    /// What the texts of a window are, for tests.
    pub texts: bool,
    /// How large everything is.
    pub zoom: f32,
    /// A text for the clipboard, until the next picture.
    copied: Option<String>,
    /// The commands that were run from the palette, the last one last.
    pub recent: Vec<(String, String)>,
    /// Hotkeys that apps have besides those of their commands.
    more_hot: BTreeMap<String, Vec<Hot>>,
    /// The key that repeats itself because somebody holds it.
    repeats: Option<Key>,
    /// What was pressed last, for hotkeys that are pressed twice.
    pressed: Option<(Win, Key, Modifiers, Leads, std::time::Instant)>,
    /// How large windows want to be when they are made.
    pub sizes: HashMap<Win, Vec2>,
    /// Windows that fly: they open beside the mouse and stay in front, whatever program is used.
    pub beside_mouse: BTreeSet<Win>,
    /// Where pop-ups were opened from, except for those that fly.
    came: HashMap<Win, Came>,
    /// The apps that have said whether recordings of the screen show their pop-ups. Those of others always do.
    pub in_recordings: BTreeMap<String, bool>,
    /// Where the windows are on the screens, in pixels.
    pub places: HashMap<Win, Rect>,
    /// The monitors, from left to right, in pixels.
    pub monitors: Vec<Rect>,
    /// Where windows were when they were saved: the monitor, their corner and their size as shares of it.
    pub wants: HashMap<Win, (usize, Option<[f64; 2]>, Option<[f64; 2]>)>,
    /// How long it took until the first window could be seen.
    pub first: Option<std::time::Duration>,
    /// Parts of apps in boxes of others.
    pub guests: BTreeMap<crate::guests::Key, crate::guests::Guest>,
    /// How the sections of an area lay in the panels of another one last, by the app and the kind of area.
    pub(crate) lending: BTreeMap<String, Panels>,
    pub(crate) next_guest: Win,
    /// An area on its way into a box, or out of it.
    pub fly: Option<crate::fly::Fly>,
    /// What the core knows of where somebody is: the window, the area, the contexts.
    here: Option<(Win, String, BTreeSet<String>)>,
    /// Which folders of the cheat sheets somebody has folded away, or opened.
    pub(crate) folded: BTreeMap<String, bool>,
    pub(crate) links: crate::links::Links,
}

/// How long a key may be held and still do its own job when it is let go.
const LEAD: f64 = 0.3;

/// How soon the second press of a key has to follow for hotkeys that are pressed twice.
const TWICE: std::time::Duration = std::time::Duration::from_millis(400);

/// So long nobody has typed anything before a tap on Shift counts that is made in the middle of a text.
const PAUSE: f64 = 1.0;

impl Shell {
    pub fn new(hello: Hello, bell: link::Bell, desk: Arc<dyn Desk>) -> Shell {
        Shell {
            look: hello.look.clone(),
            touch: hello.touch,
            apps: Apps::new(hello, bell),
            windows: vec![],
            folded: crate::sheet::folded(&*desk),
            links: Default::default(),
            desk,
            live: Default::default(),
            toasts: vec![],
            notes: vec![],
            has_notes: false,
            carry: None,
            outside: None,
            asks: vec![],
            tip: String::new(),
            tips: Default::default(),
            over: Default::default(),
            over_told: Default::default(),
            over_input: vec![],
            hot: vec![],
            front: 0,
            next_win: 0,
            next_area: 0,
            next_toast: 0,
            later: Default::default(),
            drags: Default::default(),
            told: Default::default(),
            closed: vec![],
            closed_inner: vec![],
            changed: false,
            unseen: false,
            sized: false,
            dressed: false,
            texts: false,
            zoom: 1.0,
            recent: vec![],
            copied: None,
            more_hot: Default::default(),
            repeats: None,
            pressed: None,
            sizes: Default::default(),
            beside_mouse: Default::default(),
            came: Default::default(),
            in_recordings: Default::default(),
            places: Default::default(),
            monitors: vec![],
            wants: Default::default(),
            first: None,
            lending: Default::default(),
            guests: Default::default(),
            next_guest: Win::MAX / 2,
            fly: None,
            here: None,
        }
    }

    /// Adds an app that can be opened.
    pub fn install(&mut self, manifest: Manifest, start: crate::apps::Starter) {
        self.apps.known.insert(manifest.name.clone(), crate::apps::Known { manifest: crate::sheet::with(manifest), start });
        self.hot.clear();
    }

    /// Takes an app away. What was open in it stays, and says that it isn't installed.
    pub fn uninstall(&mut self, app: &str) {
        self.apps.stop(app);
        self.apps.again(app);
        self.apps.known.remove(app);
        self.told.retain(|_, a| a != app);
        self.desk.gone(app);
        self.hot.clear();
    }

    /// Ends an app and starts it anew, with everything that was open in it.
    pub fn start_again(&mut self, app: &str) {
        self.stop(app);
        self.apps.again(app);
    }

    /// Ends an app. Its areas say so, and offer to start it again.
    pub fn stop(&mut self, app: &str) {
        self.apps.stop(app);
        self.ended(app);
    }

    /// Ends an app that nobody uses: nothing of it is open, and nobody has told it to do anything for so long. Whoever wants
    /// something of it later starts it again without knowing. False: it is still used.
    pub fn end_unused(&mut self, app: &str, long: std::time::Duration) -> bool {
        if !self.apps.is_idle(app, long) || self.open_apps().iter().any(|a| a == app) || self.guests.values().any(|g| g.app == app) {
            return false;
        }
        self.apps.rest(app);
        self.ended(app);
        true
    }

    /// An app doesn't run any more.
    fn ended(&mut self, app: &str) {
        self.told.retain(|a, x| {
            if x == app {
                self.links.told.remove(a);
            }
            x != app
        });
        self.desk.gone(app);
        self.over(app, None);
    }

    /// An app that is part of this program: it runs on a thread of its own.
    pub fn add(&mut self, services: Arc<dyn umodo_host::Services>, make: fn() -> Box<dyn umodo_host::App>) {
        let manifest = make().manifest();
        let name = manifest.name.clone();
        self.install(manifest, Arc::new(move |bell| Ok(umodo_host::start(&name, make, services.clone(), bell))));
    }

    pub fn look(&mut self, l: Look) {
        self.look = l.clone();
        self.apps.look(l);
        self.dressed = false;
    }

    /// The hotkeys have to be asked for again.
    pub fn new_hotkeys(&mut self) {
        self.hot.clear();
    }

    pub(crate) fn later(&self, f: impl FnOnce(&mut Shell) + 'static) {
        self.later.borrow_mut().push(Box::new(f));
    }

    /// Something is made with the apps that there are.
    pub fn make<R>(&mut self, f: impl FnOnce(&mut Maker) -> R) -> R {
        let known = &self.apps.known;
        let find = |n: &str| known.get(n).map(|k| k.manifest.clone());
        f(&mut Maker { known: &find, next: &mut self.next_area })
    }

    // ----- windows -------------------------------------------------------------------------------------

    pub fn window(&self, w: Win) -> Option<&Window> {
        self.windows.iter().find(|x| x.id == w)
    }

    pub fn window_mut(&mut self, w: Win) -> Option<&mut Window> {
        self.windows.iter_mut().find(|x| x.id == w)
    }

    pub fn work(&mut self, w: Win) -> Option<&mut Work> {
        self.window_mut(w).map(|w| w.now_mut())
    }

    /// A new window with a workspace in it.
    pub fn add_window(&mut self, work: Work, popup: bool) -> Win {
        self.next_win += 1;
        let id = self.next_win;
        self.windows.push(Window { id, works: vec![work], active: 0, popup, maximized: false, bare: false, top: false });
        self.front = id;
        self.changed();
        id
    }

    pub fn open_window(&mut self, app: &str) -> Win {
        let w = self.make(|m| m.work(app, "", Value::Null));
        self.add_window(w, false)
    }

    /// A window that lies over the screen, for an app that draws on it. It has the panels of an area, closed at first, the tips
    /// bar and what pops up, and nothing where the area itself would be: there is what lies behind the window.
    pub fn add_over(&mut self, app: &str, kind: &str, state: Value) -> Win {
        let mut w = self.make(|m| m.work(app, kind, state));
        for t in w.inner.values_mut().flat_map(|i| &mut i.tabs) {
            [Edge::Left, Edge::Right, Edge::Top, Edge::Bottom].into_iter().for_each(|e| t.panels.side_mut(e).turn(false));
        }
        let id = self.add_window(w, false);
        self.over.insert(id, Over { kind: kind.into(), tips: Some(TipsBar::default()), scale: 1.0, ..Default::default() });
        id
    }

    /// An app draws over the screen, in another way than before, or not any more: its panels come, follow or go. How they are is
    /// kept for the next time.
    pub fn over(&mut self, app: &str, now: Option<Over>) {
        let has = self.over.keys().copied().find(|w| self.app_over(*w) == app);
        let key = format!("over-{app}");
        match (has, now) {
            (None, Some(o)) => {
                let w = self.add_over(app, &o.kind, o.state.clone());
                self.over.insert(w, o);
                if let Some(a) = self.area_of(w) {
                    let was = self.desk.remembered(&key);
                    self.arrange(a, &was);
                }
            }
            (Some(w), Some(o)) => {
                self.over.insert(w, o);
            }
            (Some(w), None) => {
                if let Some(a) = self.area_of(w) {
                    let now = self.arrangement(a);
                    if now != self.desk.remembered(&key) {
                        self.desk.remember(&key, &now);
                    }
                }
                let with: Vec<Win> = self.windows.iter().map(|x| x.id).filter(|x| *x == w || self.over_of(*x) == Some(w)).collect();
                with.into_iter().for_each(|x| self.close_window(x));
            }
            (None, None) => (),
        }
    }

    /// The app that a window over the screen is for.
    pub fn app_over(&self, w: Win) -> &str {
        self.window(w).and_then(|w| w.now().apps.values().next()).map_or("", |a| &a.now().app)
    }

    /// Whether recordings of the screen leave out what an app has over it.
    pub fn is_secret(&self, app: &str) -> bool {
        self.in_recordings.get(app) == Some(&false)
    }

    /// Somebody has dragged a window over the screen to another place.
    pub fn over_moved(&mut self, w: Win, at: [i32; 4]) {
        let Some(o) = self.over.get_mut(&w) else { return };
        let by = [at[0] - o.at[0], at[1] - o.at[1]];
        o.takes.iter_mut().for_each(|t| *t = [t[0] + by[0], t[1] + by[1], t[2] + by[0], t[3] + by[1]]);
        o.at = at;
        let app = self.app_over(w).to_string();
        self.apps.say(&app, ToApp::Event { name: "over-moved".into(), with: json!({ "at": at }) });
    }

    /// Where a window over the screen is, and how.
    pub fn is_over(&self, w: Win) -> Option<&Over> {
        self.over.get(&w)
    }

    /// The window over the screen that this one is, or that it was opened from.
    pub fn over_of(&self, w: Win) -> Option<Win> {
        if self.over.contains_key(&w) { Some(w) } else { self.over_of(self.belongs_to(w)?) }
    }

    /// The small window that was opened from one over the screen last, such as the cheat sheet.
    pub fn over_popup(&self, w: Win) -> Option<Win> {
        self.windows.iter().rev().map(|x| x.id).find(|x| *x != w && self.over_of(*x) == Some(w))
    }

    /// Where a window over the screen takes the mouse, in points: on what it shows, and everywhere while a menu of it or a small
    /// window is open, so that a click beside closes that. Anywhere else, it is for what lies behind.
    pub fn taken(&self, w: Win) -> Vec<Rect> {
        let Some(l) = self.live.get(&w) else { return vec![] };
        if self.over_popup(w).is_some() || l.palette.is_some() || self.carry.is_some() || self.menu_open(w) {
            return vec![l.geo.all.0];
        }
        let sides = l.geo.inner.iter().flat_map(|i| &i.sides).chain(l.geo.groups.iter().flat_map(|g| &g.sides));
        let mut all = l.covers.clone();
        all.extend(sides.flat_map(|s| &s.divisions).map(|d| d.rect));
        all.extend(l.geo.groups.iter().filter_map(|g| g.tips));
        all.extend(&l.floats);
        if let Some(o) = self.over.get(&w).filter(|o| o.shows) {
            let k = o.scale * self.zoom;
            let here = |x: i32, y: i32| pos2((x - o.at[0]) as f32 / k, (y - o.at[1]) as f32 / k);
            all.extend(o.takes.iter().map(|t| Rect::from_min_max(here(t[0], t[1]), here(t[2], t[3]))));
        }
        all
    }

    /// Tells the apps that draw over the screen what has changed in their windows there.
    pub fn tell_over(&mut self) {
        for w in self.over.keys().copied().collect::<Vec<_>>() {
            let Some(area) = self.area_of(w) else { continue };
            let (o, k) = (&self.over[&w], self.over[&w].scale * self.zoom);
            let px = |v: f32, from: i32| from + (v * k).round() as i32;
            let clear = self.clear(area).filter(|c| c.is_positive()).map(|c| [px(c.min.x, o.at[0]), px(c.min.y, o.at[1]), px(c.max.x, o.at[0]), px(c.max.y, o.at[1])]);
            let now = json!({ "area": area, "keys": self.over_popup(w).is_some() || self.types(w) || self.menu_open(w), "clear": clear });
            if self.over_told.get(&w) != Some(&now) {
                let app = self.app_over(w).to_string();
                self.apps.say(&app, ToApp::Event { name: "over".into(), with: now.clone() });
                self.over_told.insert(w, now);
            }
        }
    }

    /// The area of a window that shows one.
    pub fn area_of(&self, w: Win) -> Option<Area> {
        self.window(w)?.now().inner.values().next().map(|i| i.now().area)
    }

    /// The part of an area that no panel lies over, as it was drawn last.
    pub fn clear(&self, area: Area) -> Option<Rect> {
        self.live.values().flat_map(|l| &l.geo.inner).find(|i| i.area == area).map(|i| i.clear)
    }

    /// How the panels of an area are, to be written down.
    pub fn arrangement(&self, area: Area) -> Value {
        let Some((win, k, s, n)) = self.find(area) else { return Value::Null };
        let Some(t) = self.window(win).map(|w| &w.works[k].inner[&s].tabs[n]) else { return Value::Null };
        let known = |n: &str| (n == t.app).then(|| self.apps.manifest(n)).flatten();
        json!(crate::model::write_tab(t, &known, &t.app))
    }

    pub fn arrange(&mut self, area: Area, to: &Value) {
        let Ok(a) = serde_json::from_value::<work::Area>(to.clone()) else { return };
        let Some(app) = self.tab_mut(area).map(|t| t.app.clone()) else { return };
        let Some(m) = self.apps.manifest(&app) else { return };
        let t = self.tab_mut(area).unwrap();
        t.panels = crate::model::read_panels(&a.panels, m.area(&t.kind).map(|a| Panels::new(&a.panels)).unwrap_or_default());
        self.changed();
    }

    /// Whether an app or the windows themselves have a field that the keyboard is for.
    pub fn types(&self, win: Win) -> bool {
        self.live.get(&win).is_some_and(|l| l.typing || l.palette.is_some()) || self.apps.running.values().any(|r| r.pictures.get(&win).is_some_and(|p| p.typing))
    }

    /// Whether a menu of an app or of the windows themselves is open. Esc closes it.
    pub fn menu_open(&self, win: Win) -> bool {
        self.live.get(&win).is_some_and(|l| l.menu) || self.apps.running.values().any(|r| r.pictures.get(&win).is_some_and(|p| !p.over_at.is_empty()))
    }

    /// What a window is called in the list of windows of the system: what it shows now.
    pub fn says(&self, w: &Window) -> (String, String) {
        let known = |n: &str| self.apps.manifest(n);
        w.now().says(&known)
    }

    /// The window that a pop-up belongs to, and stays above: the one it was opened from, or a main one once that is closed.
    pub fn belongs_to(&self, w: Win) -> Option<Win> {
        let from = self.came.get(&w).filter(|_| self.window(w).is_some_and(|x| x.popup))?;
        self.window(from.win).or(self.windows.iter().find(|x| !x.popup)).map(|x| x.id)
    }

    /// Whether a window stays above those of all programs: because it is pinned, or belongs to one that is.
    pub fn on_top(&self, w: Win) -> bool {
        self.window(w).is_some_and(|x| x.top) || self.belongs_to(w).is_some_and(|o| self.on_top(o))
    }

    /// A pop-up belongs to the window that it was opened from.
    pub(crate) fn comes_from(&mut self, w: Win, from: Win) {
        let from = Came { win: from, apps: self.apps_of(from) };
        self.came.insert(w, from);
    }

    /// The apps that a pop-up goes with. A main window belongs to no app.
    fn apps_of(&self, w: Win) -> BTreeSet<String> {
        let Some(x) = self.window(w).filter(|x| x.popup) else { return Default::default() };
        let mut l: BTreeSet<String> = x.now().tabs().map(|t| t.app.clone()).collect();
        l.extend(self.came.get(&w).into_iter().flat_map(|f| f.apps.iter().cloned()));
        l
    }

    /// The pop-ups that go with an app.
    pub fn popups_of(&self, app: &str) -> Vec<Win> {
        self.windows.iter().map(|w| w.id).filter(|w| self.apps_of(*w).contains(app)).collect()
    }

    /// Whether recordings of the screen show a window.
    pub fn recorded(&self, w: Win) -> bool {
        self.apps_of(w).iter().all(|a| self.in_recordings.get(a) != Some(&false))
    }

    pub fn close_window(&mut self, w: Win) {
        self.windows.retain(|x| x.id != w);
        self.came.remove(&w);
        self.live.remove(&w);
        self.apps.forget(w);
        self.no_guests(|k| k.0 == w);
        let over = self.over.remove(&w).is_some();
        self.over_told.remove(&w);
        if self.front == w {
            self.front = self.windows.iter().rev().map(|w| w.id).find(|w| self.over_of(*w).is_none()).unwrap_or(0);
        }
        if !over && self.windows.iter().all(|w| self.over_of(w.id).is_some()) {
            self.asks.push(Ask::Quit);
        }
        self.changed();
    }

    /// Opens what a workspace file has: its windows, or just apps in a tab.
    pub fn open_work(&mut self, w: &work::Work, into: Option<Win>) {
        let title = w.head.title.clone().unwrap_or_default();
        let used = self.words();
        if let Some(a) = &w.apps {
            let mut k = self.make(|m| m.read(a));
            k.title = title;
            Self::own_words(&used, k.tabs_mut());
            match into.and_then(|w| self.window_mut(w)) {
                Some(w) => {
                    w.works.push(k);
                    w.active = w.works.len() - 1;
                }
                None => {
                    self.add_window(k, false);
                }
            }
        }
        let all: Vec<&work::Window> = w.windows.iter().filter(|x| !x.tabs.is_empty() || x.apps.is_some()).collect();
        let mut new: Vec<Window> = all.iter().map(|x| {
            self.next_win += 1;
            let id = self.next_win;
            self.make(|m| m.window(id, x))
        }).collect();
        // Links can go from one window to another.
        Self::own_words(&used, new.iter_mut().flat_map(|w| w.works.iter_mut()).flat_map(|k| k.tabs_mut()));
        for (x, new) in all.into_iter().zip(new) {
            let id = new.id;
            if x.at.is_some() || x.size.is_some() {
                let n = x.monitor.as_deref().and_then(|m| m.parse::<usize>().ok()).unwrap_or(1).max(1) - 1;
                self.wants.insert(id, (n, x.at, x.size));
            }
            if new.maximized {
                self.asks.push(Ask::Maximize(id));
            }
            if let Some(into) = into.and_then(|w| self.window_mut(w)) {
                into.works.extend(new.works);
                into.active = into.works.len() - 1;
            } else {
                self.front = id;
                self.windows.push(new);
            }
        }
        self.changed();
    }

    /// All that is open, to be opened again the next time.
    pub fn as_work(&self) -> work::Work {
        let known = |n: &str| self.apps.manifest(n);
        let mut all = write_all(&self.windows.iter().filter(|w| !self.over.contains_key(&w.id)).collect::<Vec<_>>(), &known);
        let kept: Vec<Win> = self.windows.iter().filter(|w| !w.popup && !self.over.contains_key(&w.id)).map(|w| w.id).collect();
        for (w, id) in all.windows.iter_mut().zip(kept) {
            let Some(p) = self.places.get(&id) else { continue };
            let Some((n, m)) = self.monitors.iter().enumerate().find(|m| m.1.contains(p.center())).or(self.monitors.iter().enumerate().next()) else { continue };
            let share = |v: f32, all: f32| (v as f64 / all.max(1.0) as f64 * 10_000.0).round() / 10_000.0;
            w.monitor = (n > 0).then(|| (n + 1).to_string());
            w.at = Some([share(p.min.x - m.min.x, m.width()), share(p.min.y - m.min.y, m.height())]);
            w.size = Some([share(p.width(), m.width()), share(p.height(), m.height())]);
        }
        all
    }

    pub(crate) fn changed(&mut self) {
        self.changed = true;
    }

    /// Tells the apps which of their areas are open now. With each frame, and when a window has closed: there may be none left that is
    /// drawn, and what an app is still busy with for that one ends with this.
    pub fn tell(&mut self) {
        let mut now: BTreeMap<Area, (String, String, Value)> = BTreeMap::new();
        for w in &self.windows {
            for t in w.works.iter().flat_map(|k| k.tabs()).filter(|t| !t.kind.is_empty()) {
                now.insert(t.area, (t.app.clone(), t.kind.clone(), t.state.clone()));
            }
        }
        for t in self.fly.iter().flat_map(|f| f.tabs()).filter(|t| !t.kind.is_empty()) {
            now.entry(t.area).or_insert_with(|| (t.app.clone(), t.kind.clone(), t.state.clone()));
        }
        let gone: Vec<(Area, String)> = self.told.iter().filter(|(a, app)| now.get(a).is_none_or(|n| n.0 != **app)).map(|(a, s)| (*a, s.clone())).collect();
        for (a, app) in gone {
            self.told.remove(&a);
            self.no_links(a);
            if self.apps.running.contains_key(&app) {
                self.apps.say(&app, ToApp::Close(a));
            }
        }
        // An app only starts when something of it is shown, so that many workspaces cost little.
        let shown: BTreeSet<Area> = self.windows.iter().flat_map(|w| w.now().inner.values().map(|i| i.now().area)).collect();
        for (area, (app, kind, state)) in now {
            if !self.told.contains_key(&area) && (shown.contains(&area) || self.apps.running.contains_key(&app)) && self.apps.known.contains_key(&app) && !self.apps.gone.contains_key(&app) {
                self.apps.say(&app, ToApp::Open(Opened { area, kind, state }));
                self.told.insert(area, app);
            }
        }
        self.tell_links();
    }

    // ----- what is opened, closed and moved ------------------------------------------------------------

    /// Where an area is: its window, workspace, slot and tab.
    pub fn find(&self, area: Area) -> Option<(Win, usize, Id, usize)> {
        self.windows.iter().find_map(|w| w.works.iter().enumerate().find_map(|(n, k)| k.find(area).map(|(s, t)| (w.id, n, s, t))))
    }

    pub fn tab_mut(&mut self, area: Area) -> Option<&mut InnerTab> {
        self.windows.iter_mut().flat_map(|w| w.works.iter_mut()).flat_map(|k| k.tabs_mut()).chain(self.fly.iter_mut().flat_map(|f| f.tabs_mut())).find(|t| t.area == area)
    }

    /// The area that was where this one is now, before others took its place.
    fn since(&self, area: Area) -> Area {
        let mut all = self.windows.iter().flat_map(|w| w.works.iter()).flat_map(|k| k.tabs()).chain(self.fly.iter().flat_map(|f| f.tabs()));
        all.find(|t| t.area == area).map_or(area, |t| t.since)
    }

    /// Shows an area and gives it the keyboard.
    pub fn focus(&mut self, area: Area) {
        // It may be in an app tab that isn't shown.
        for w in &mut self.windows {
            for (n, k) in w.works.iter_mut().enumerate() {
                let hidden = k.apps.iter().find_map(|(g, a)| a.tabs.iter().position(|t| t.stash.as_ref().is_some_and(|s| s.inner.values().any(|i| i.tabs.iter().any(|t| t.area == area)))).map(|t| (*g, t)));
                if let Some((g, t)) = hidden {
                    k.switch(g, t);
                }
                if let Some((s, t)) = k.find(area) {
                    k.inner.get_mut(&s).unwrap().active = t;
                    k.focus = Some(s);
                    if k.full.is_some() && k.full != Some(Full::Inner(s)) {
                        k.full = None;
                    }
                    w.active = n;
                    self.front = w.id;
                    self.asks.push(Ask::Front(w.id));
                    self.changed = true;
                    return;
                }
            }
        }
    }

    /// Goes to a window that has the app, or opens one: "window" is a new window with just the app, as it first looks.
    pub fn open_or_focus(&mut self, app: &str, kind: &str, how: &str) {
        let has = |t: &InnerTab| t.app == app && (kind.is_empty() || t.kind == kind);
        let at = |k: &Work| k.tabs().find(|t| has(t)).map(|t| t.area).or_else(|| k.apps.values().flat_map(|a| &a.tabs).filter_map(|t| t.stash.as_ref()).flat_map(|s| s.inner.values()).flat_map(|i| &i.tabs).find(|t| has(t)).map(|t| t.area));
        // The window that was used last comes first.
        let mut all: Vec<&Window> = self.windows.iter().collect();
        all.sort_by_key(|w| w.id != self.front);
        if let Some(a) = all.iter().find_map(|w| w.works.iter().find_map(at)) {
            return self.focus(a);
        }
        if how == "window" || self.windows.is_empty() {
            let w = self.open_window(app);
            if !kind.is_empty() {
                self.open(app, kind, How::Best, None, Value::Null);
            }
            self.asks.push(Ask::Front(w));
        } else {
            // An app that is asked for by its name gets an area of its own, also where the app in front would take it in.
            self.put(app, kind, How::Best, None, Value::Null, kind.is_empty());
        }
    }

    /// The apps that have an area in some window.
    pub fn open_apps(&self) -> Vec<String> {
        let mut l: Vec<String> = self.windows.iter().flat_map(|w| &w.works).flat_map(|k| k.tabs().map(|t| t.app.clone()).chain(k.apps.values().flat_map(|a| a.tabs.iter().map(|t| t.app.clone()))).collect::<Vec<_>>()).collect();
        l.sort();
        l.dedup();
        l
    }

    /// Whether an app lets an area of another one into its own area.
    pub fn accepts(&self, app: &str, other: &str) -> bool {
        if app == other || self.apps.known.get(app).is_none() {
            return true;
        }
        match self.apps.known[app].manifest.accepts {
            Accepts::Any => true,
            Accepts::Own => other == "idex",
            Accepts::None => false,
        }
    }

    /// Opens a part of an app.
    pub fn open(&mut self, app: &str, kind: &str, how: How, from: Option<Area>, state: Value) -> Option<Area> {
        self.put(app, kind, how, from, state, false)
    }

    /// `whole`: not into the area of another app. A small window whose state says {"at": "mouse"} flies there.
    fn put(&mut self, app: &str, kind: &str, how: How, from: Option<Area>, mut state: Value, whole: bool) -> Option<Area> {
        let fly = how == How::PopUp && state["at"] == "mouse";
        if fly {
            state.as_object_mut()?.remove("at");
        }
        let m = self.apps.manifest(app)?;
        let kind = if kind.is_empty() { m.starts_with().to_string() } else { kind.to_string() };
        let from = from.and_then(|a| self.find(a)).or_else(|| {
            let w = self.windows.iter().filter(|w| !w.popup).find(|w| w.id == self.front).or(self.windows.iter().find(|w| !w.popup))?;
            let k = w.now();
            let s = k.focus.filter(|s| k.inner.contains_key(s)).or(k.inner.keys().next().copied())?;
            Some((w.id, w.active, s, k.inner[&s].active))
        });
        if how == How::Best {
            // The one that is there already. A question about something else is another one.
            let same = |t: &InnerTab| t.app == app && kind.split_once('/').map_or(t.kind == kind && t.part.is_empty(), |(k, p)| t.kind == k && t.part == p) && (m.single || has_all(&t.state, &state));
            let there = self.windows.iter().flat_map(|w| &w.works).flat_map(|k| k.tabs()).find(|t| same(t)).map(|t| t.area);
            if let Some(a) = there {
                if m.single && !state.is_null() {
                    self.apps.say(app, ToApp::Run(Run { command: "show".into(), args: state.into(), area: Some(a) }));
                }
                self.focus(a);
                return Some(a);
            }
        }
        let size = m.area(kind.split('/').next().unwrap_or("")).and_then(|k| k.size);
        let tab = self.make(|x| x.tab(app, &kind, state.clone()));
        let area = tab.area;
        let Some((win, work, slot, n)) = from.filter(|_| !matches!(how, How::Window | How::PopUp)) else {
            let w = self.make(|x| {
                let mut w = x.work(app, &kind, state);
                w.inner.values_mut().next().unwrap().tabs = vec![tab];
                w
            });
            let from = Came { win: self.front, apps: self.apps_of(self.front) };
            let w = self.add_window(w, how == How::PopUp);
            if how == How::PopUp && fly {
                self.beside_mouse.insert(w);
                self.window_mut(w)?.top = true;
            } else if how == How::PopUp {
                self.came.insert(w, from);
            }
            if let Some([x, y]) = size {
                self.sizes.insert(w, Vec2::new(x, y));
            }
            return Some(area);
        };
        let w = self.window(win)?;
        let k = &w.works[work];
        let group = k.group_of(slot)?;
        let here = k.apps[&group].now().app.clone();
        let old = &k.inner[&slot].tabs[n];
        // A launcher, or the list of areas, makes way for what was picked in it.
        let launcher = self.is_empty(old);
        let fits = (here == app || !whole && self.accepts(&here, app)) && here != LAUNCHER;
        let make = |s: &mut Shell| s.make(|x| x.app(app));
        let area_of = tab.area;
        match how {
            _ if !fits || (here == LAUNCHER && how != How::Behind) => {
                // It gets an app area, or a tab of one.
                let t = make(self);
                let i = Inner { tabs: vec![tab], ..Default::default() };
                let kept = {
                    let k = &self.window(win)?.works[work];
                    // An area of that app beside this one takes it.
                    k.apps.iter().find(|(g, a)| **g != group && a.now().app == app).map(|(g, _)| *g)
                };
                let k = &mut self.window_mut(win)?.works[work];
                match how {
                    How::Beside | How::Below => {
                        let side = if how == How::Beside { tmec::Edge::Right } else { tmec::Edge::Bottom };
                        let before: BTreeSet<Id> = k.surface.group.keys().copied().collect();
                        let placed = k.surface.place();
                        if let Some((op, _)) = k.surface.cut(&placed, Target::Group(group), side, None) {
                            k.note();
                            let _ = k.surface.apply(&op);
                        }
                        let new = k.surface.group.keys().copied().find(|g| !before.contains(g));
                        match new {
                            Some(g) => fill(k, g, t, i),
                            None => k.add_app(group, t, i),
                        }
                    }
                    _ if launcher && here == LAUNCHER => {
                        let was = k.apps[&group].active;
                        k.add_app(group, t, i);
                        k.take_app(group, was);
                        let last = k.apps[&group].tabs.len() - 1;
                        k.switch(group, last);
                    }
                    How::Best | How::Tab if kept.is_some() => {
                        let g = kept.unwrap();
                        let s = k.apps[&g].now().last.filter(|s| k.inner.contains_key(s)).or_else(|| k.inner.keys().copied().find(|s| k.surface.group_of(*s) == Some(g)));
                        if let Some(x) = s.and_then(|s| k.inner.get_mut(&s)) {
                            x.tabs.extend(i.tabs);
                            x.active = x.tabs.len() - 1;
                            k.focus = s;
                        }
                    }
                    _ => k.add_app(group, t, i),
                }
            }
            How::Here => {
                let i = self.window_mut(win)?.works[work].inner.get_mut(&slot)?;
                i.tabs[n] = tab;
                i.active = n;
            }
            How::Best | How::Tab | How::Behind => {
                let i = self.window_mut(win)?.works[work].inner.get_mut(&slot)?;
                if launcher {
                    i.tabs[n] = tab;
                    i.active = n;
                } else {
                    i.tabs.insert(n + 1, tab);
                    if how != How::Behind {
                        i.active = n + 1;
                    }
                }
            }
            How::Beside | How::Below => {
                let k = &mut self.window_mut(win)?.works[work];
                let side = if how == How::Beside { tmec::Edge::Right } else { tmec::Edge::Bottom };
                let before: BTreeSet<Id> = k.surface.slot.keys().copied().collect();
                let placed = k.surface.place();
                if let Some((op, _)) = k.surface.cut(&placed, Target::Slot(slot), side, None) {
                    k.note();
                    let _ = k.surface.apply(&op);
                }
                match k.surface.slot.keys().copied().find(|s| !before.contains(s)) {
                    Some(s) => {
                        k.inner.insert(s, Inner { tabs: vec![tab], ..Default::default() });
                        k.focus = Some(s);
                    }
                    None => {
                        let i = k.inner.get_mut(&slot)?;
                        i.tabs.push(tab);
                        i.active = i.tabs.len() - 1;
                    }
                }
            }
            How::PopUp | How::Window => (),
        }
        if how != How::Behind {
            let k = &mut self.window_mut(win)?.works[work];
            if let Some((s, _)) = k.find(area_of) {
                k.focus = Some(s);
                k.full = None;
            }
        }
        self.changed();
        self.offer(area);
        Some(area)
    }

    /// Closes a tab of an inner area. The last one of an app leaves the list of its areas.
    pub fn close_inner(&mut self, win: Win, slot: Id, n: usize) {
        let popup = self.window(win).is_some_and(|w| w.popup);
        let Some(k) = self.work(win) else { return };
        let Some(i) = k.inner.get(&slot) else { return };
        if popup && i.tabs.len() < 2 {
            return self.close_window(win);
        }
        let Some(t) = i.tabs.get(n).cloned() else { return };
        let list = t.is_list();
        let group = k.group_of(slot);
        let several = group.is_some_and(|g| k.surface.group[&g].panes.leaves().len() > 1);
        if i.tabs.len() > 1 {
            let i = k.inner.get_mut(&slot).unwrap();
            i.tabs.remove(n);
            if i.active > n || i.active == i.tabs.len() {
                i.active -= 1;
            }
        } else if several {
            // A neighbour takes its place.
            k.note();
            if let Ok(s) = k.surface.without(Target::Slot(slot)) {
                k.surface = s;
            }
            self.sort_out(win);
        } else if list || t.app == LAUNCHER {
            let g = group.unwrap();
            let n = k.apps[&g].active;
            return self.close_app(win, g, n);
        } else {
            let app = k.apps[&group.unwrap()].now().app.clone();
            let new = self.make(|m| m.list(&app));
            self.work(win).unwrap().inner.get_mut(&slot).unwrap().tabs = vec![new];
        }
        if !list {
            self.closed_inner.push((slot, t));
        }
        self.changed();
    }

    /// Closes an app tab. The last one of an area takes the area with it, and the last area leaves the launcher.
    pub fn close_app(&mut self, win: Win, group: Id, n: usize) {
        let popup = self.window(win).is_some_and(|w| w.popup);
        let Some(k) = self.work(win) else { return };
        let Some(a) = k.apps.get(&group) else { return };
        let (tabs, app) = (a.tabs.len(), a.tabs.get(n).map(|t| t.app.clone()).unwrap_or_default());
        if tabs > 1 {
            if let Some(t) = k.take_app(group, n) {
                self.closed.push((win, group, t));
            }
        } else if popup {
            return self.close_window(win);
        } else if k.apps.len() > 1 {
            k.note();
            let area = k.apps[&group].clone();
            let taken = k.take_app(group, 0);
            k.apps.insert(group, area);
            if let Ok(s) = k.surface.without(Target::Group(group)) {
                k.surface = s;
            }
            self.closed.extend(taken.map(|t| (win, group, t)));
            self.sort_out(win);
        } else if app != LAUNCHER {
            let taken = k.take_app(group, 0);
            self.closed.extend(taken.map(|t| (win, group, t)));
            let (t, i) = self.make(|m| (m.app(LAUNCHER), m.tab(LAUNCHER, "", Value::Null)));
            fill(self.work(win).unwrap(), group, t, Inner { tabs: vec![i], ..Default::default() });
        } else {
            return self.close_work(win, None);
        }
        self.changed();
    }

    /// Closes everything of an app, wherever it is, and ends it. It starts again when something of it is opened.
    pub fn quit_app(&mut self, app: &str) {
        for win in self.windows.iter().map(|w| w.id).collect::<Vec<_>>() {
            let Some((was, all)) = self.window(win).map(|w| (w.active, w.works.len())) else { continue };
            for n in 0..all {
                match self.window_mut(win) {
                    Some(w) if n < w.works.len() => w.active = n,
                    _ => break,
                }
                while let Some(k) = self.window(win).map(|w| w.now()) {
                    let outer = k.apps.iter().find_map(|(g, a)| Some((*g, a.tabs.iter().position(|t| t.app == app)?)));
                    let inner = k.inner.iter().find_map(|(s, i)| Some((*s, i.tabs.iter().position(|t| t.app == app)?)));
                    match (outer, inner) {
                        (Some((g, n)), _) => self.close_app(win, g, n),
                        (_, Some((s, n))) => self.close_inner(win, s, n),
                        _ => break,
                    }
                }
            }
            if let Some(w) = self.window_mut(win) {
                w.active = was.min(w.works.len() - 1);
            }
        }
        self.apps.stop(app);
        self.apps.again(app);
        self.changed();
    }

    /// Closes a workspace; the last one closes the window.
    pub fn close_work(&mut self, win: Win, n: Option<usize>) {
        let Some(w) = self.window_mut(win) else { return };
        let n = n.unwrap_or(w.active);
        if w.works.len() < 2 {
            return self.close_window(win);
        }
        w.works.remove(n);
        if w.active > n || w.active == w.works.len() {
            w.active -= 1;
        }
        self.changed();
    }

    pub fn new_work(&mut self, win: Win) {
        let k = self.make(|m| m.work(LAUNCHER, "", Value::Null));
        if let Some(w) = self.window_mut(win) {
            w.works.push(k);
            w.active = w.works.len() - 1;
        }
        self.changed();
    }

    /// Another app tab in an area, with the launcher in it or what its bar says.
    pub fn new_app_tab(&mut self, win: Win, group: Id) {
        let Some(k) = self.work(win) else { return };
        let Some(a) = k.apps.get(&group) else { return };
        let app = if a.bar.new == NewTab::Launcher { LAUNCHER.to_string() } else { a.now().app.clone() };
        let (t, i) = self.make(|m| (m.app(&app), m.tab(&app, "", Value::Null)));
        self.work(win).unwrap().add_app(group, t, Inner { tabs: vec![i], ..Default::default() });
        self.changed();
    }

    pub fn new_inner_tab(&mut self, win: Win, slot: Id) {
        let Some(k) = self.work(win) else { return };
        let Some(i) = k.inner.get(&slot) else { return };
        let (how, now) = (i.bar.new, i.now().clone());
        let group = k.group_of(slot);
        let app = group.map_or(now.app.clone(), |g| k.apps[&g].now().app.clone());
        let new = self.make(|m| match how {
            NewTab::Launcher => m.list(&app),
            NewTab::Same => m.tab(&now.app, &now.kind, Value::Null),
            NewTab::Last => m.tab(&now.app, &now.kind, now.state.clone()),
        });
        let i = self.work(win).unwrap().inner.get_mut(&slot).unwrap();
        i.tabs.insert(i.active + 1, new);
        i.active += 1;
        self.changed();
    }

    pub fn reopen_app(&mut self) {
        if let Some((w, g, t)) = self.closed.pop() {
            let win = if self.window(w).is_some() { w } else { self.front };
            let Some(k) = self.work(win) else { return };
            let g = if k.apps.contains_key(&g) { g } else { k.focus.and_then(|s| k.group_of(s)).or(k.apps.keys().next().copied()).unwrap() };
            k.put_app(g, t);
            self.changed();
        }
    }

    pub fn reopen_inner(&mut self) {
        if let Some((s, mut t)) = self.closed_inner.pop() {
            self.next_area += 1;
            t.area = self.next_area;
            let win = self.front;
            let Some(k) = self.work(win) else { return };
            let slot = Some(s).filter(|s| k.inner.contains_key(s)).or(k.focus).filter(|s| k.inner.contains_key(s));
            let Some(i) = slot.and_then(|s| k.inner.get_mut(&s)) else { return };
            i.tabs.push(t);
            i.active = i.tabs.len() - 1;
            self.changed();
        }
    }

    /// Turns the app of an area into another one, as its switcher does.
    pub fn switch_app(&mut self, win: Win, group: Id, app: &str) {
        let Some(k) = self.work(win) else { return };
        let Some(a) = k.apps.get(&group) else { return };
        // One of its tabs already is that app.
        if let Some(n) = a.tabs.iter().position(|t| t.app == app) {
            k.switch(group, n);
        } else {
            let was = a.active;
            let (t, i) = self.make(|m| (m.app(app), m.tab(app, "", Value::Null)));
            let k = self.work(win).unwrap();
            k.note();
            k.add_app(group, t, Inner { tabs: vec![i], ..Default::default() });
            // In place of the one that was there, which can be opened again.
            if let Some(t) = k.take_app(group, was) {
                let last = k.apps[&group].tabs.len() - 1;
                let new = k.apps.get_mut(&group).unwrap().tabs.remove(last);
                k.apps.get_mut(&group).unwrap().tabs.insert(was, new);
                k.apps.get_mut(&group).unwrap().active = was;
                self.closed.push((win, group, t));
            }
        }
        self.changed();
    }

    /// Turns an inner area into another kind.
    pub fn switch_inner(&mut self, win: Win, slot: Id, app: &str, kind: &str) {
        let new = self.make(|m| m.tab(app, kind, Value::Null));
        let area = new.area;
        if let Some(i) = self.work(win).and_then(|k| k.inner.get_mut(&slot)) {
            let n = i.active.min(i.tabs.len() - 1);
            let old = std::mem::replace(&mut i.tabs[n], new);
            if !old.is_list() {
                self.closed_inner.push((slot, old));
            }
        }
        self.changed();
        self.offer(area);
    }

    /// Splits, joins, swaps or resizes areas.
    pub fn tile(&mut self, win: Win, op: &Op) -> bool {
        let Some(k) = self.work(win) else { return false };
        let small = matches!(op, Op::Move { .. } | Op::Resize { .. });
        if !small {
            k.note();
        }
        if k.surface.apply(op).is_err() {
            if !small {
                k.before.pop();
            }
            return false;
        }
        self.sort_out(win);
        self.changed();
        true
    }

    /// Goes back to how the areas lay before the last change.
    pub fn untile(&mut self, win: Win) {
        if let Some(k) = self.work(win) {
            if let Some((s, a, i)) = k.before.pop() {
                (k.surface, k.apps, k.inner) = (s, a, i);
                k.focus = k.focus.filter(|s| k.inner.contains_key(s)).or(k.inner.keys().next().copied());
                self.changed();
            }
        }
    }

    /// After areas were split or joined: new ones get their launchers, and what belonged to old ones goes.
    pub(crate) fn tidy(&mut self, win: Win) {
        self.sort_out(win);
    }

    fn sort_out(&mut self, win: Win) {
        let Some(k) = self.work(win) else { return };
        k.apps.retain(|g, _| k.surface.group.contains_key(g));
        k.inner.retain(|s, _| k.surface.slot.contains_key(s));
        let new: Vec<Id> = k.surface.group.keys().copied().filter(|g| !k.apps.contains_key(g)).collect();
        for g in new {
            let (t, i) = self.make(|m| (m.app(LAUNCHER), m.tab(LAUNCHER, "", Value::Null)));
            fill(self.work(win).unwrap(), g, t, Inner { tabs: vec![i], ..Default::default() });
        }
        let k = self.work(win).unwrap();
        let new: Vec<Id> = k.surface.slot.keys().copied().filter(|s| !k.inner.contains_key(s)).collect();
        for s in new {
            let app = self.work(win).and_then(|k| k.group_of(s).map(|g| k.apps[&g].now().app.clone())).unwrap_or(LAUNCHER.into());
            // An app with one kind of area has nothing to pick from.
            let one = self.apps.known.get(&app).map(|k| k.manifest.areas.iter().filter(|a| !a.hidden).count()) == Some(1);
            let t = self.make(|m| if one { m.tab(&app, "", Value::Null) } else { m.list(&app) });
            self.work(win).unwrap().inner.insert(s, Inner { tabs: vec![t], ..Default::default() });
        }
        let k = self.work(win).unwrap();
        for (g, a) in k.apps.iter_mut() {
            let n = a.active.min(a.tabs.len() - 1);
            let last = &mut a.tabs[n].last;
            if last.is_none_or(|s| !k.inner.contains_key(&s)) {
                *last = k.surface.group[g].panes.leaves().first().and_then(|p| k.surface.pane[p].line.leaves().first().copied());
            }
        }
        if k.focus.is_none_or(|s| !k.inner.contains_key(&s)) {
            k.focus = k.inner.keys().next().copied();
        }
        // Areas that came or went make the surface's numbers for its handles old.
        let mut hand = Hand::default();
        (hand.bullets, hand.scope) = (k.hand.bullets, k.hand.scope);
        k.hand = hand;
    }

    /// The tab that was closed last lives on elsewhere.
    pub(crate) fn forget_closed(&mut self) {
        self.closed_inner.pop();
    }

    /// A toast that asks something. It stays longer.
    pub fn ask(&mut self, icon: &str, text: impl Into<String>, buttons: Vec<(String, String, String, Args)>) {
        self.toast(icon, text, None);
        if let Some(t) = self.toasts.last_mut() {
            t.until += 25.0;
            t.buttons = buttons;
        }
    }

    /// A question about something that goes on. It stays until somebody answers, or it is settled.
    pub fn ask_about(&mut self, about: &str, icon: &str, text: impl Into<String>, buttons: Vec<(String, String, String, Args)>) {
        self.unask(about);
        self.ask(icon, text, buttons);
        if let Some(t) = self.toasts.last_mut() {
            (t.about, t.until) = (about.into(), f64::MAX);
        }
    }

    /// What a question was about is over.
    pub fn unask(&mut self, about: &str) {
        self.toasts.retain(|t| t.about != about);
    }

    pub fn toast(&mut self, icon: &str, text: impl Into<String>, undo: Option<(String, String, Args)>) {
        self.next_toast += 1;
        let time = self.live.values().map(|l| l.time).fold(0.0, f64::max);
        self.toasts.push(Toast { icon: icon.into(), text: text.into(), until: time + if undo.is_some() { 9.0 } else { 5.0 }, undo, buttons: vec![], about: String::new(), n: self.next_toast });
        if self.toasts.len() > 4 && let Some(n) = self.toasts.iter().position(|t| t.about.is_empty()) {
            self.toasts.remove(n);
        }
    }

    /// A line of an app over the windows of all programs.
    pub fn note(&mut self, app: &str, note: Note) {
        self.notes.retain(|x| x.app != app || x.note.name != note.name);
        if note.text.is_empty() {
            return;
        }
        if !self.has_notes {
            return self.toast(&note.icon, note.text, None);
        }
        self.next_toast += 1;
        self.notes.push(Noted { app: app.into(), note, n: self.next_toast });
    }

    // ----- what apps say -------------------------------------------------------------------------------

    fn heard(&mut self, app: &str, m: FromApp) {
        match m {
            FromApp::Say(s) => self.said(app, s),
            FromApp::Saved { area, state } => {
                if self.guest_is(area, None, None, state.clone()) {
                    return;
                }
                if let Some(t) = self.tab_mut(area) {
                    if t.state != state {
                        t.state = state;
                        self.changed();
                    }
                }
            }
            FromApp::Gone(why) => {
                self.ended(app);
                if !why.is_empty() {
                    let name = self.apps.known.get(app).map_or(app.to_string(), |k| k.manifest.title.clone());
                    eprintln!("{app} stopped: {why}");
                    self.toast("bug", format!("{name} stopped. Its areas offer to start it again."), None);
                }
            }
            FromApp::Ready(_) => self.hot.clear(),
            _ => (),
        }
    }

    fn said(&mut self, app: &str, s: Say) {
        match s {
            Say::Title { area, title, icon } => {
                let known = self.apps.known.get(app).cloned();
                self.guest_title(area, &title, &icon);
                if let Some(t) = self.tab_mut(area) {
                    t.title = title;
                    t.icon = if icon.is_empty() { known.and_then(|k| k.manifest.area(&t.kind).map(|a| a.icon.clone())).unwrap_or_default() } else { icon };
                }
            }
            Say::Open { app: other, kind, how, from, state } => {
                let other = if other.is_empty() { app.to_string() } else { other };
                // From a box: in place of what is in it, or beside the area that the box is in.
                let mut from = from;
                if let Some((k, _)) = from.and_then(|a| self.guest_of(a)) {
                    let of = k.1;
                    if how == How::Here {
                        self.guest_is(from.unwrap(), Some(&other), Some(kind), state);
                        return;
                    }
                    from = Some(of);
                }
                self.open(&other, &kind, how, from, state);
            }
            Say::Close(a) if let Some((k, g)) = self.guest_of(a) => {
                // Whoever shows it decides what becomes of it.
                let (with, host) = (json!({ "area": k.1, "key": k.2 }), g.host.clone());
                self.apps.say(&host, ToApp::Event { name: "embed-close".into(), with });
            }
            Say::Close(a) => {
                if let Some((w, k, s, n)) = self.find(a) {
                    if let Some(x) = self.window_mut(w) {
                        x.active = k;
                    }
                    self.close_inner(w, s, n);
                }
            }
            Say::Become { area, kind, state } => {
                if self.guest_is(area, None, Some(kind.clone()), state.clone()) {
                    return;
                }
                if let Some((w, k, s, n)) = self.find(area) {
                    let mut new = self.make(|m| m.tab(app, &kind, state));
                    if let Some(r) = self.apps.running.get_mut(app) {
                        let high: Vec<_> = r.used.iter().filter(|((a, p), _)| *a == area && *p != Part::Main).map(|((_, p), s)| ((new.area, p.clone()), *s)).collect();
                        r.used.extend(high);
                    }
                    if let Some(x) = self.window_mut(w) {
                        // What lies beside it stays as it is, and its panels are as they were when it was of that kind last.
                        let t = &mut x.works[k].inner.get_mut(&s).unwrap().tabs[n];
                        (new.since, new.before, new.link) = (t.since, std::mem::take(&mut t.before), t.link.take());
                        if t.app == new.app && t.part.is_empty() && new.part.is_empty() {
                            new.before.insert(t.kind.clone(), t.own());
                            new.panels = new.before.remove(&new.kind).unwrap_or(new.panels);
                        }
                        let now = new.area;
                        *t = new;
                        // What it followed has shown itself already.
                        if let Some(f) = self.links.told.remove(&area) {
                            self.links.told.insert(now, f);
                        }
                    }
                    self.changed();
                }
            }
            Say::Focus(a) => self.focus(a),
            Say::Section { area, name, show } => self.section(area, &name, show),
            Say::Fly { area, name, size } => drop(self.fly_section(area, &name, size, None)),
            Say::Arrange { area, to } => {
                if self.find(area).is_none() {
                } else if to.is_null() {
                    let ui = self.arrangement(area);
                    self.apps.say(app, ToApp::Event { name: "arrangement".into(), with: json!({ "area": area, "ui": ui }) });
                } else {
                    self.arrange(area, &to);
                }
            }
            Say::Hotkeys { when, all } => {
                let l: Vec<Hot> = all.into_iter().filter_map(|(k, command, args)| { let once = k.strip_suffix(" twice"); Some(Hot { twice: once.is_some(), keys: umodo_formats::keys::Keys::read(&keys::plain(once.unwrap_or(&k))).ok()?, when: vec![when.clone()], app: app.into(), area: String::new(), anywhere: false, command, args }) }).collect();
                self.more_hot.insert(app.into(), l);
                self.hot.clear();
            }
            Say::Toast { icon, text, undo } => self.toast(&icon, text, undo.map(|(c, a)| (app.to_string(), c, a))),
            Say::Note(n) => self.note(app, n),
            Say::Tip(s) => self.tip = s,
            Say::TipsBar(t) if t == TipsBar::default() => drop(self.tips.remove(app)),
            Say::TipsBar(t) => drop(self.tips.insert(app.into(), t)),
            Say::Contexts(_) => (),
            Say::Run { app: other, command, args } => {
                let from = args.0.get("from").and_then(Value::as_u64);
                self.run(&other, &command, args, from);
            }
            Say::Drag(l) => self.carry = Some(Carry::Load(l)),
            Say::Copy(s) => self.copied = Some(s),
            Say::Changed(a) if self.guest_changed(a) => (),
            Say::Changed(a) => self.apps.say(app, ToApp::Save(a)),
            Say::Chosen { area, what } => self.chosen(area, what),
            Say::Over(o) => self.over(app, o),
            Say::OverInput(all) => {
                let all = all.iter().filter_map(umodo_host::input::event).collect();
                let w = self.over.keys().copied().find(|w| self.app_over(*w) == app);
                self.over_input.extend(w.map(|w| (w, all)));
            }
        }
    }

    /// Shows or hides a section, in the panels of the area or in those of its app.
    pub fn section(&mut self, area: Area, name: &str, show: Option<bool>) {
        let Some((w, k, s, n)) = self.find(area) else { return self.section_lent(area, name, show) };
        let Some(x) = self.window_mut(w) else { return };
        let work = &mut x.works[k];
        let its = work.surface.group_of(s).and_then(|g| work.apps.get_mut(&g)).map(|a| &mut a.now_mut().panels).filter(|p| p.find(name).is_some());
        let t = &mut work.inner.get_mut(&s).unwrap().tabs[n];
        match its.filter(|_| t.panels.find(name).is_none()) {
            Some(p) => p.show(name, show),
            None => t.panels.show(name, show),
        }
        self.changed();
    }

    /// Runs a command: of an app, of the shell (""), or of the core.
    pub fn run(&mut self, app: &str, command: &str, args: Args, area: Option<Area>) {
        if !app.is_empty() && app != "umodo" {
            if !self.desk.hand_over(app, command, &args) {
                self.apps.say(app, ToApp::Run(Run { command: command.into(), args, area }));
            }
            return;
        }
        // The windows know a part of an app in a box by the area that it lies in.
        let area = area.map(|a| self.guest_of(a).map_or(a, |(k, _)| k.1));
        if !self.does(command, &args, area) {
            match self.desk.run(command, &args.0, area) {
                Ok(v) => {
                    // The core can answer with what the shell has to open.
                    if let Some(app) = v.get("app").and_then(Value::as_str) {
                        let text = |k: &str| v.get(k).and_then(Value::as_str).unwrap_or("").to_string();
                        let how = args.0.get("how").or(v.get("how")).and_then(|h| serde_json::from_value(h.clone()).ok()).unwrap_or_default();
                        self.open(app, &text("kind"), how, area, v.get("state").cloned().unwrap_or(Value::Null));
                    }
                }
                Err(e) => self.toast("circle-alert", e, None),
            }
        }
    }

    // ----- frames --------------------------------------------------------------------------------------

    /// Before the windows are drawn: what the apps have said, and textures that nobody needs any more.
    pub fn before(&mut self, ctx: &Context) {
        if !self.dressed {
            if self.touch {
                metalcore::fingers::expect(ctx);
            }
            Arc::new(host::theme(&self.look)).apply(ctx);
            metalcore::theme::keep_still(ctx, self.look.still);
            self.dressed = true;
        }
        if ctx.zoom_factor() != self.zoom {
            ctx.set_zoom_factor(self.zoom);
        }
        if self.hot.is_empty() {
            let mut all = keys::of(&crate::commands::manifest());
            all.iter_mut().for_each(|h| (h.app, h.anywhere) = (String::new(), true));
            all.extend(self.apps.known.values().flat_map(|k| keys::of(&k.manifest)));
            all.extend(self.more_hot.values().flatten().cloned());
            self.hot = self.desk.hotkeys(all);
        }
        for (app, m) in self.apps.hear(ctx) {
            self.heard(&app, m);
        }
        self.tell();
        self.apps.sweep(ctx);
    }

    /// Files that another program carries over a window, or lets go there. They can go wherever files of Umodo's own can.
    /// Without any, they have left it again.
    pub fn files(&mut self, win: Win, paths: Vec<String>, let_go: bool) {
        let Some(first) = paths.first() else {
            if self.outside.is_some_and(|o| o.0 == win) {
                (self.outside, self.carry) = (None, None);
            }
            return;
        };
        let text = first.trim_end_matches('/').rsplit('/').next().unwrap_or_default().to_string();
        self.carry = Some(Carry::Load(umodo_host::Load { kind: "files".into(), icon: "file".into(), text, items: paths, ..Default::default() }));
        self.outside = Some((win, let_go));
    }

    /// Draws a window, in a frame that has its size.
    pub fn show(&mut self, ui: &mut Ui, win: Win) {
        let ctx = ui.ctx().clone();
        let t = Theme::of(&ctx);
        // Clear of what the system or a keyboard has on the page.
        let all = ui.max_rect().intersect(ctx.content_rect());
        let first = self.live.entry(win).or_default().frame != Some(ctx.cumulative_frame_nr());
        if !first {
            // What was opened in the first pass is there in the second.
            self.tell();
        }
        let Some(at) = self.windows.iter().position(|w| w.id == win) else { return };
        // Where things are. In a second pass of the same frame, with the sizes that the first one found.
        let over = self.over.contains_key(&win);
        let popup = self.windows[at].popup || over;
        let bare = self.windows[at].bare;
        let head = Rect::from_min_max(all.min, pos2(all.max.x, all.min.y + if over { 0.0 } else { HEAD }));
        let area = Rect::from_min_max(pos2(all.min.x, head.max.y), all.max);
        if first && self.fly.as_ref().is_some_and(|f| f.win == win) {
            self.fly_on(ui, area);
        }
        self.lend(win);
        let plan = Plan { ui, t: &t, apps: &self.apps, desk: &*self.desk, bare, popup, over: over.then(|| self.over[&win].tips.is_some()), touch: self.touch };
        let (groups, inner, placed) = plan.work(self.windows[at].now_mut(), area);
        let geo = Geo { win, all: Rect2(all), head: Rect2(head), work: Rect2(area), groups, inner, placed };
        // Of what the shell shows itself, only its bars of tabs and the cheat sheets move with the right button.
        let bars = geo.inner.iter().filter_map(|i| i.bar.as_ref()).chain(geo.groups.iter().filter_map(|g| g.bar.as_ref()));
        let sheets = crate::sheet::places(self, &geo).into_iter().map(|p| p.clip);
        metalcore::pan::only(&ctx, bars.filter(|b| b.rows.0 > b.rows.1).map(|b| b.rect).chain(sheets).collect());
        let asks = self.route(ui, &geo, first);
        let live = self.live.get_mut(&win).unwrap();
        live.geo = geo.clone();
        live.frame = Some(ctx.cumulative_frame_nr());
        live.size = all.size();
        let was = self.heights(&geo);
        let drag = match &self.carry {
            Some(Carry::Load(l)) => Some(l.clone()),
            _ => None,
        };
        let frame = Frame {
            window: win,
            n: 0,
            size: all.size(),
            ppp: ctx.pixels_per_point(),
            time: ctx.input(|i| i.time),
            focused: ctx.input(|i| i.focused),
            max_texture: ctx.input(|i| i.max_texture_side),
            events: vec![],
            places: vec![],
            drag,
            let_go: self.outside == Some((win, true)),
            texts: self.texts,
            vkc0: self.live.get(&win).is_some_and(|l| l.held.vkc0),
        };
        let mut said = self.apps.draw(&ctx, &frame, asks);
        said.extend(self.guests(&ctx, &geo, &frame));
        if self.lends_anew(win) {
            // In this frame already, if it hasn't been drawn twice.
            ctx.request_discard("the panels get other sections");
            if !ctx.will_discard() {
                ctx.request_repaint();
            }
        }
        // Sections that turned out higher or lower than they were taken for: once more, with the right sizes.
        if self.heights(&geo) != was {
            ctx.request_discard("the sections of panels have other heights");
        }
        crate::view::window(self, ui, &geo);
        self.after(&ctx, win, first);
        for (app, m) in said {
            self.heard(&app, m);
        }
        // Those that follow an area show what is chosen there in the next picture.
        if std::mem::take(&mut self.links.news) {
            ctx.request_repaint();
        }
        if over && let Some(l) = self.live.get_mut(&win) {
            let floats = ctx.memory(|m| {
                let all = m.areas().visible_layer_ids().into_iter().filter(|l| matches!(l.order, egui::Order::Middle | egui::Order::Foreground));
                all.filter_map(|l| m.area_rect(l.id)).collect()
            });
            let news = std::mem::replace(&mut l.floats, floats) != l.floats || ctx.input(|i| !i.events.is_empty());
            (l.menu, l.typing) = (egui::Popup::is_any_open(&ctx), ctx.text_edit_focused());
            // What has just gone is among them still.
            if news && !l.floats.is_empty() && !l.menu {
                ctx.request_repaint_after_secs(0.05);
            }
        }
    }

    fn heights(&self, geo: &Geo) -> Vec<Option<Vec2>> {
        geo.sections().map(|(_, _, x, slot, group)| {
            let (app, area, name) = self.about_section(geo, slot, group, &x.name)?;
            self.apps.running.get(&app)?.used.get(&(area, Part::Section(name))).map(|v| v.round())
        }).collect()
    }

    /// The app and the area that a section of a panel is about.
    pub(crate) fn about(&self, geo: &Geo, slot: Option<Id>, group: Id) -> Option<(String, Area)> {
        if let Some(s) = slot {
            return geo.slot(s).map(|i| (i.app.clone(), i.area));
        }
        let k = self.window(geo.win)?.now();
        let a = k.apps.get(&group)?.now();
        let i = a.last.and_then(|s| k.inner.get(&s)).or_else(|| k.inner.iter().find(|(s, _)| k.group_of(**s) == Some(group)).map(|x| x.1))?;
        Some((a.app.clone(), i.now().area))
    }

    /// What the UI and the apps' keys asked for.
    fn after(&mut self, ctx: &Context, win: Win, first: bool) {
        let mut again = false;
        let later = std::mem::take(&mut *self.later.borrow_mut());
        for f in later {
            f(self);
            again = true;
        }
        if std::mem::take(&mut self.sized) {
            ctx.request_discard("the edges have moved");
            // If this frame has had enough of that, in the next one.
            again = !ctx.will_discard();
        }
        if !first {
            if again {
                ctx.request_repaint();
            }
            return;
        }
        if let Some(s) = self.copied.take() {
            ctx.copy_text(s);
        }
        // Keys that the app had no use for, and what is left of the wheel.
        let names: Vec<String> = self.apps.running.keys().cloned().collect();
        for name in names {
            let Some(p) = self.apps.running.get_mut(&name).and_then(|r| r.pictures.get_mut(&win)) else { continue };
            let (keys, commands, wheel) = (std::mem::take(&mut p.keys), std::mem::take(&mut p.commands), std::mem::take(&mut p.wheel));
            let next = p.again;
            for c in commands {
                ctx.output_mut(|o| o.commands.push(c));
            }
            for (k, m) in keys {
                again |= self.key(win, k, None, m, Leads::default());
            }
            if wheel != Vec2::ZERO {
                again |= self.wheel(win, wheel);
            }
            let left = next - ctx.input(|i| i.time);
            if left < 3600.0 {
                ctx.request_repaint_after(std::time::Duration::from_secs_f64(left.max(0.0)));
            }
        }
        // The same of parts of apps in boxes.
        let now = ctx.input(|i| i.time);
        let guests: Vec<(crate::guests::Key, String, Win, Option<f64>)> = self.guests.iter().filter(|(k, g)| k.0 == win && g.here).map(|(k, g)| (k.clone(), g.app.clone(), g.win, g.saves())).collect();
        for (_, app, w, saves) in guests {
            let Some(p) = self.apps.running.get_mut(&app).and_then(|r| r.pictures.get_mut(&w)) else { continue };
            let (keys, commands) = (std::mem::take(&mut p.keys), std::mem::take(&mut p.commands));
            let left = std::mem::take(&mut p.wheel);
            let next = p.again.min(saves.unwrap_or(f64::MAX));
            if left != Vec2::ZERO {
                self.unmoved(win, w, left);
            }
            commands.into_iter().for_each(|c| ctx.output_mut(|o| o.commands.push(c)));
            for (k, m) in keys {
                again |= self.key(win, k, None, m, Leads::default());
            }
            if next - now < 3600.0 {
                ctx.request_repaint_after(std::time::Duration::from_secs_f64((next - now).max(0.0)));
            }
        }
        // What the mouse carries is let go. The app under it was told in this frame.
        if self.carry.is_some() && self.outside.map_or_else(|| ctx.input(|i| !i.pointer.any_down()), |o| o == (win, true)) {
            self.outside = None;
            crate::view::drop_carried(self, ctx, win);
            again = true;
        }
        if let Some(l) = self.live.get(&win) {
            let (time, drawing, n) = (l.time, self.over.contains_key(&win), self.toasts.len());
            self.toasts.retain_mut(|t| {
                // Who draws over the screen isn't asked anything now.
                if drawing && !t.buttons.is_empty() {
                    t.until = t.until.max(time + 25.0);
                }
                t.until > time
            });
            again |= n != self.toasts.len();
        }
        self.say_where(win, ctx.input(|i| i.focused) || self.apps.patient);
        if again {
            self.tell();
            ctx.request_repaint();
        }
    }

    /// Lets the core know where somebody is, for hotkeys, triggers and menus.
    fn say_where(&mut self, win: Win, focused: bool) {
        if !focused {
            if self.here.as_ref().is_some_and(|h| h.0 == win) {
                self.here = None;
                self.desk.here(None);
            }
            return;
        }
        let (area, held) = self.own_contexts(win);
        if self.here.as_ref().is_none_or(|h| (h.0, &h.1, &h.2) != (win, &area, &held)) {
            self.desk.here(Some((&area, &held)));
            self.here = Some((win, area, held));
        }
    }

    /// A part of an app in a box had no use for so much of a drag with the right button. If that is all of it, its host moves.
    fn unmoved(&mut self, win: Win, guest: Win, by: Vec2) {
        let Some((app, scale)) = self.guests.iter().find(|(k, g)| k.0 == win && g.win == guest).map(|(_, g)| (g.app.clone(), (g.name(), g.scale))) else { return };
        let lets = self.apps.running.get(&app).and_then(|r| r.pictures.get(&guest)).is_some_and(|p| p.lets);
        let Some(l) = self.live.get_mut(&win) else { return };
        let Some(Slide::Box { name, host, from, left }) = &mut l.slide else { return };
        if *name != scale.0 {
            return;
        }
        *left += by * scale.1;
        let Some(at) = l.at else { return };
        if !lets && (at - *from).length() < 14.0 || (at - *from - *left).length() > 1.5 {
            return;
        }
        let button = |pos, pressed, modifiers| Event::PointerButton { pos, button: egui::PointerButton::Secondary, pressed, modifiers };
        let far = pos2(crate::guests::FAR, crate::guests::FAR);
        let ctrl = Modifiers { ctrl: true, command: true, ..Default::default() };
        let mut to = vec![];
        for a in [&*name, &*host] {
            to.extend([(a.clone(), Event::PointerMoved(far)), (a.clone(), button(far, false, Modifiers::NONE))]);
        }
        to.extend([Event::PointerMoved(*from), button(*from, true, ctrl), Event::PointerMoved(at)].map(|e| (host.clone(), e)));
        l.first.extend(to);
        l.guest_grab = None;
        l.slide = None;
    }

    /// The division of a panel that lies here, if there is more in it than is seen.
    fn long_panel(&self, win: Win, at: Pos2) -> bool {
        self.live.get(&win).is_some_and(|l| l.geo.inner.iter().flat_map(|i| &i.sides).chain(l.geo.groups.iter().flat_map(|g| &g.sides)).flat_map(|s| &s.divisions).any(|d| d.rect.contains(at) && d.long > if d.edge.upright() { d.body.height() } else { d.body.width() } + 0.5))
    }

    /// What is left of the wheel scrolls the panel under the mouse.
    fn wheel(&mut self, win: Win, by: Vec2) -> bool {
        let Some(at) = self.live.get(&win).and_then(|l| l.at) else { return false };
        self.wheel_at(win, at, by)
    }

    fn wheel_at(&mut self, win: Win, at: Pos2, by: Vec2) -> bool {
        let Some(l) = self.live.get(&win) else { return false };
        let geo = &l.geo;
        let find = |sides: &[SideGeo]| sides.iter().flat_map(|s| &s.divisions).find(|d| d.rect.contains(at)).map(|d| (d.edge, d.n, d.long, d.body));
        let hit = geo.inner.iter().find_map(|i| find(&i.sides).map(|d| (d, Some(i.slot), i.group))).or_else(|| geo.groups.iter().find_map(|g| find(&g.sides).map(|d| (d, None, g.id))));
        let Some(((edge, n, long, body), slot, group)) = hit else { return false };
        let Some(d) = self.division(win, group, slot, edge, n) else { return false };
        let was = d.scroll;
        let (by, room) = if edge.upright() { (by.y, body.height()) } else { (by.x + by.y, body.width()) };
        d.scroll = (d.scroll - by).clamp(0.0, (long - room).max(0.0));
        d.scroll != was
    }

    pub(crate) fn panels(&mut self, win: Win, group: Id, slot: Option<Id>) -> Option<&mut Panels> {
        let k = self.work(win)?;
        match slot {
            Some(s) => k.inner.get_mut(&s).map(|i| &mut i.now_mut().panels),
            None => k.apps.get_mut(&group).map(|a| &mut a.now_mut().panels),
        }
    }

    pub(crate) fn division(&mut self, win: Win, group: Id, slot: Option<Id>, edge: Edge, n: usize) -> Option<&mut Div> {
        self.panels(win, group, slot)?.side_mut(edge).divisions.get_mut(n)
    }

    /// Runs the hotkey that a key is, if there is one that holds.
    fn key(&mut self, win: Win, key: Key, physical: Option<Key>, m: Modifiers, leads: Leads) -> bool {
        if self.window(win).is_none() {
            return false;
        }
        let who = self.keeps(win, self.live.get(&win).and_then(|l| l.guest.as_ref()));
        let (app, kind, area) = who.map_or(Default::default(), |w| (w.app, w.kind, Some(w.area)));
        let held = self.contexts(win);
        let again = self.pressed.take().is_some_and(|p| (p.0, p.1, p.2, p.3) == (win, key, m, leads) && p.4.elapsed() < TWICE);
        let repeats = self.repeats == Some(key);
        let hot = {
            let holds = |h: &Hot| h.is(key, physical, m, leads) && (h.anywhere || h.app.is_empty() || h.app == app) && (h.area.is_empty() || h.area == kind) && h.when.iter().all(|c| keys::is_so(c, &h.app, &held));
            let twice = |h: &Hot| h.twice && holds(h);
            let second = if again && !repeats { keys::best(self.hot.iter(), &twice).cloned() } else { None };
            if second.is_none() && !repeats && self.hot.iter().any(twice) {
                self.pressed = Some((win, key, m, leads, std::time::Instant::now()));
            }
            second.or_else(|| keys::best(self.hot.iter(), &|h: &Hot| !h.twice && holds(h)).cloned())
        };
        let Some(h) = hot else { return false };
        self.run(&h.app, &h.command, h.args, area);
        true
    }

    /// The contexts that hold now.
    pub fn contexts(&self, win: Win) -> BTreeSet<String> {
        let mut out = self.own_contexts(win).1;
        out.extend(self.desk.contexts());
        out
    }

    /// The area that has the keyboard in a window, "explorer/contents", and what holds there without what the core knows of.
    pub(crate) fn own_contexts(&self, win: Win) -> (String, BTreeSet<String>) {
        let mut out = BTreeSet::new();
        let mut area = String::new();
        let Some(w) = self.window(win) else { return (area, out) };
        let k = w.now();
        let on = self.keeps(win, self.live.get(&win).and_then(|l| l.guest.as_ref()));
        if let Some(crate::lent::Keeps { app, kind, win: w, .. }) = on {
            if let Some(p) = self.apps.running.get(&app).and_then(|r| r.pictures.get(&w)) {
                out.extend(p.contexts.iter().cloned());
                if p.typing {
                    out.insert("core:text-field".into());
                }
            }
            area = format!("{app}/{kind}");
            out.insert(format!("{app}:{kind}"));
            if self.over_of(win).is_some() {
                out.insert(format!("{app}:over-screen"));
            }
            out.insert(app);
        }
        if k.hand.bullets {
            out.insert("core:tiling".into());
        }
        if self.carry.is_some() {
            out.insert("core:dragging".into());
        }
        (area, out)
    }

    /// Which app gets which input, and where its parts are.
    fn route(&mut self, ui: &Ui, geo: &Geo, first: bool) -> BTreeMap<String, (Vec<Place>, Vec<Event>)> {
        let win = geo.win;
        let ctx = ui.ctx();
        let focus = self.window(win).and_then(|w| w.now().focus);
        let mut out: BTreeMap<String, (Vec<Place>, Vec<Event>)> = BTreeMap::new();
        let front = ctx.input(|i| i.focused) || self.apps.patient;
        for i in &geo.inner {
            if i.kind.is_empty() || i.part == crate::sheet::SHEET || !self.apps.known.contains_key(&i.app) || i.main.width() < 1.0 || i.main.height() < 1.0 {
                continue;
            }
            // Over the screen, the program behind the window may draw what the area would show.
            let over = self.over.get(&win);
            if i.part.is_empty() && over.is_some_and(|o| !o.shows) {
                continue;
            }
            let bare = over.is_some() || self.apps.known.get(&i.app).and_then(|k| k.manifest.area(&i.kind)).is_some_and(|a| a.bare);
            let rect = if bare { i.main } else { i.main.shrink2(egui::vec2(8.0, 6.0)) };
            let (area, part) = if i.part.is_empty() { (i.area, Part::Main) } else { (i.leads, Part::Section(i.part.clone())) };
            let alone = !i.part.is_empty() && !self.apps.known[&i.app].manifest.section(&i.part).is_some_and(|s| s.fills);
            let p = Place { area, since: self.since(area), kind: i.kind.clone(), part, rect, clip: i.clear, focus: front && focus == Some(i.slot), room: i.room, alone, flat: false, eye: None, still: false };
            out.entry(i.app.clone()).or_default().0.push(p);
        }
        for (side, d, x, slot, group) in geo.sections() {
            let Some((app, area, name)) = self.about_section(geo, slot, group, &x.name) else { continue };
            let Some(known) = self.apps.known.get(&app) else { continue };
            let lent = crate::lent::from(&x.name).is_some();
            let kind = slot.and_then(|s| geo.slot(s)).map_or(String::new(), |i| i.lent.as_ref().filter(|_| lent).map_or(&i.kind, |l| &l.1).clone());
            let about = known.manifest.section(&name);
            let first = side.edge == Edge::Top && side.divisions.first().is_some_and(|f| f.n == d.n) && d.strip.is_none();
            let room = if first { slot.and_then(|s| geo.slot(s)).map_or([0.0; 2], |i| i.room) } else { [0.0; 2] };
            let focus = front && slot.is_none_or(|s| focus == Some(s));
            if let (Some(h), Some(w)) = (x.head, about.map(|a| a.head).filter(|w| *w > 0.0)) {
                if !x.upright {
                    let r = Rect::from_min_max(pos2(h.max.x - w - 24.0, h.min.y), pos2(h.max.x - 24.0, h.max.y));
                    out.entry(app.clone()).or_default().0.push(Place { area, since: self.since(area), kind: kind.clone(), part: Part::Head(name.clone()), rect: r, clip: r.intersect(d.body), focus, room: [0.0; 2], alone: false, flat: false, eye: None, still: false });
                }
            }
            // The windows draw the cheat sheet themselves.
            if x.folded || !x.clip.is_positive() || x.name == crate::sheet::SHEET {
                continue;
            }
            out.entry(app).or_default().0.push(Place { area, since: self.since(area), kind, part: Part::Section(name), rect: x.body, clip: x.clip, focus, room, alone: false, flat: !side.edge.upright(), eye: None, still: false });
        }
        if first {
            let guests: Vec<(crate::guests::Key, String)> = self.guests.iter().filter(|(k, g)| k.0 == win && g.here).map(|(k, g)| (k.clone(), g.name())).collect();
            guests.iter().for_each(|(_, n)| drop(out.insert(n.clone(), Default::default())));
            self.keys_to_drawn(ctx, win);
            self.input(ui, geo, &mut out);
            for (k, n) in guests {
                if let (Some((_, l)), Some(g)) = (out.remove(&n), self.guests.get_mut(&k)) {
                    g.events = l.iter().map(|e| crate::guests::mapped(g, e)).collect();
                }
            }
        }
        out
    }

    /// Whether nothing is in it yet: the list of areas, or what an app shows that takes areas of all others.
    pub(crate) fn is_empty(&self, t: &InnerTab) -> bool {
        t.app == LAUNCHER || t.kind.is_empty() || self.apps.known.get(&t.app).is_some_and(|k| k.manifest.accepts == Accepts::Any && k.manifest.starts_with() == t.kind)
    }

    /// Who the mouse belongs to at a place: an app, or the shell.
    fn owner(&self, ctx: &Context, geo: &Geo, at: Pos2) -> String {
        let win = geo.win;
        // What pops up from the shell is above everything.
        if ctx.layer_id_at(at).is_some_and(|l| l.order > egui::Order::Middle) {
            return String::new();
        }
        for (name, r) in &self.apps.running {
            if r.pictures.get(&win).is_some_and(|p| p.over_at.iter().any(|o| o.contains(at))) {
                return name.clone();
            }
        }
        let l = &self.live[&win];
        if l.covers.iter().any(|c| c.contains(at)) || self.window(win).is_some_and(|w| w.now().hand.bullets || w.now().hand.menu.is_some() || w.now().hand.held.is_some()) {
            return String::new();
        }
        for (_, _, x, slot, group) in geo.sections() {
            if x.clip.contains(at) && !x.folded {
                return self.about_section(geo, slot, group, &x.name).map(|a| a.0).unwrap_or_default();
            }
            // What the app has in the header of its section.
            if let Some(h) = x.head.filter(|h| h.contains(at) && !x.upright) {
                let app = self.about_section(geo, slot, group, &x.name).map(|a| a.0).unwrap_or_default();
                let w = self.section_of(geo, slot, group, &x.name).map_or(0.0, |s| s.head);
                return if w > 0.0 && at.x > h.max.x - w - 24.0 && at.x < h.max.x - 24.0 { app } else { String::new() };
            }
        }
        // Panels that lie over an area cover it.
        let covered = geo.inner.iter().flat_map(|i| &i.sides).chain(geo.groups.iter().flat_map(|g| &g.sides)).flat_map(|s| &s.divisions).any(|d| d.rect.contains(at));
        if covered {
            return String::new();
        }
        geo.inner.iter().find(|i| i.main.contains(at) && !i.kind.is_empty()).map(|i| i.app.clone()).unwrap_or_default()
    }

    fn input(&mut self, ui: &Ui, geo: &Geo, out: &mut BTreeMap<String, (Vec<Place>, Vec<Event>)>) {
        let win = geo.win;
        let ctx = ui.ctx().clone();
        let (mut events, time, focused, down) = ctx.input(|i| (i.events.clone(), i.time, i.focused, i.pointer.any_down()));
        if focused {
            self.front = win;
        }
        // The mouse may be over something else without having moved: when a panel closes, or tiling mode begins.
        if let Some((at, seen, held)) = self.live.get(&win).filter(|l| l.grab.is_none()).and_then(|l| Some((l.at?, l.seen.clone(), l.guest_grab.clone()))) {
            let owner = self.owner(&ctx, geo, at);
            // The part of an app that lies in a box under it has it too.
            let guest = held.or_else(|| self.guest_at(win, &owner, at).map(|k| self.guests[&k].name()));
            let under = [owner].into_iter().filter(|o| !o.is_empty()).chain(guest).collect();
            if seen != under && !events.iter().any(|e| matches!(e, Event::PointerMoved(_) | Event::PointerGone)) {
                events.insert(0, Event::PointerMoved(at));
            }
        }
        let mut live = self.live.remove(&win).unwrap_or_default();
        live.time = time;
        let shell_types = ctx.text_edit_focused() || live.palette.is_some();
        for (app, e) in std::mem::take(&mut live.first) {
            if let Some(x) = out.get_mut(&app) {
                x.1.push(e);
            }
        }
        for e in events {
            // Shift, Ctrl and Alt come twice: as a change of what is held, and as keys of their own. Nobody needs the second,
            // which would end a tap on Shift as if another key had been pressed, and would be taken for the key of a hotkey.
            if let Event::Key { key, pressed, .. } = &e && modifier(*key) {
                if matches!(key, Key::SuperLeft | Key::SuperRight) {
                    live.system = *pressed;
                }
                continue;
            }
            if matches!(e, Event::Key { pressed: true, .. } | Event::Text(_) | Event::Ime(_)) {
                live.wrote = time;
            }
            self.live.insert(win, live);
            if matches!(e, Event::Key { pressed: true, .. } | Event::PointerButton { pressed: true, .. } | Event::MouseWheel { .. }) {
                self.tap(win, tmec::Key::Other, time, shell_types);
            }
            let at = match &e {
                Event::PointerMoved(p) => Some(*p),
                Event::PointerButton { pos, .. } => Some(*pos),
                Event::Touch { pos, .. } => Some(*pos),
                _ => None,
            };
            let owner = at.map(|p| self.owner(&ctx, geo, p));
            live = self.live.remove(&win).unwrap();
            let mut give = |app: &str, e: Event| {
                if let Some(x) = out.get_mut(app) {
                    x.1.push(e);
                }
            };
            let in_box = live.guest.as_ref().and_then(|k| self.guests.get(k)).filter(|g| g.here).map(|g| (g.name(), g.app.clone(), g.win));
            let typing = move |s: &Shell, app: &str| {
                let (app, win) = in_box.as_ref().filter(|b| b.0 == app).map_or((app, win), |b| (b.1.as_str(), b.2));
                s.apps.running.get(app).and_then(|r| r.pictures.get(&win)).is_some_and(|p| p.typing)
            };
            let focus_app = self.keeps(win, live.guest.as_ref()).map_or(String::new(), |k| k.name);
            match e {
                Event::PointerMoved(p) if live.pull.is_some() => {
                    live.at = Some(p);
                    let (mut pull, alt) = (live.pull.unwrap(), live.modifiers.alt);
                    self.live.insert(win, live);
                    self.pulled(geo, &mut pull, p, alt, time);
                    live = self.live.remove(&win).unwrap();
                    live.pull = Some(pull);
                    live.sheet &= !pull.on;
                }
                Event::PointerButton { pos, button, pressed: false, modifiers } if live.pull.is_some_and(|p| p.button == button) => {
                    if live.pull.take().is_some_and(|p| !p.on) {
                        // Nothing was dragged, so it is a click like any other.
                        let to = owner.unwrap();
                        give(&to, Event::PointerMoved(pos));
                        for pressed in [true, false] {
                            give(&to, Event::PointerButton { pos, button, pressed, modifiers });
                        }
                        live.seen.insert(to);
                    }
                }
                Event::PointerMoved(p) if let Some(Slide::Panel { from, last, on }) = &mut live.slide => {
                    live.at = Some(p);
                    *on |= (p - *from).length() > 6.0;
                    if *on {
                        let (at, by) = (*from, p - *last);
                        *last = p;
                        self.live.insert(win, live);
                        self.wheel_at(win, at, by);
                        live = self.live.remove(&win).unwrap();
                        ctx.set_cursor_icon(egui::CursorIcon::Grabbing);
                    }
                }
                Event::PointerButton { button: egui::PointerButton::Secondary, pressed: false, modifiers, .. } if let Some(Slide::Panel { from, on, .. }) = &live.slide => {
                    let (from, on, to) = (*from, *on, owner.unwrap());
                    live.slide = None;
                    live.held.right = false;
                    if !on && !live.right_used {
                        for pressed in [true, false] {
                            give(&to, Event::PointerButton { pos: from, button: egui::PointerButton::Secondary, pressed, modifiers });
                        }
                    }
                }
                Event::PointerMoved(p) => {
                    live.at = Some(p);
                    let owner = owner.unwrap();
                    let over = geo.at(p).map(|i| i.slot);
                    live.over = over;
                    // What is under the mouse is what hotkeys are about, unless something is being written.
                    if let Some(s) = over.filter(|_| live.grab.is_none() && !typing(self, &focus_app) && !shell_types) {
                        if let Some(k) = self.work(win) {
                            if k.focus != Some(s) {
                                k.focus = Some(s);
                            }
                        }
                    }
                    // An app that has the mouse keeps it while a button is down, except for what it carries out of itself.
                    let to = match &live.grab {
                        Some(g) if self.carry.is_none() => g.clone(),
                        _ => owner,
                    };
                    // The part of an app in the box under it.
                    let guest = live.guest_grab.clone().or_else(|| if live.grab.is_none() || self.carry.is_some() { self.guest_at(win, &to, p).map(|k| self.guests[&k].name()) } else { None });
                    for a in std::mem::take(&mut live.seen) {
                        if a != to && live.grab.as_deref() != Some(&a) && guest.as_ref() != Some(&a) {
                            give(&a, Event::PointerGone);
                        } else if a != to {
                            live.seen.insert(a);
                        }
                    }
                    if !to.is_empty() {
                        give(&to, Event::PointerMoved(p));
                        live.seen.insert(to);
                    }
                    if let Some(g) = guest {
                        give(&g, Event::PointerMoved(p));
                        live.seen.insert(g);
                    }
                }
                Event::PointerButton { pos, button, pressed, modifiers } => {
                    live.at = Some(pos);
                    let owner = owner.unwrap();
                    if live.pull.is_some() {
                        continue;
                    }
                    if pressed && live.grab.is_none() && let Some(p) = self.takes_hold(geo, &live, pos, button) {
                        live.pull = Some(p);
                        live.leads.iter_mut().for_each(|l| l.used = true);
                        std::mem::take(&mut live.seen).iter().for_each(|a| give(a, Event::PointerGone));
                        continue;
                    }
                    // With Ctrl, the outermost of what can move here does.
                    let outer = button == egui::PointerButton::Secondary && (modifiers.ctrl || modifiers.command);
                    if pressed && outer && live.grab.is_none() && !owner.is_empty() {
                        self.live.insert(win, live);
                        let long = self.long_panel(win, pos);
                        live = self.live.remove(&win).unwrap();
                        if long {
                            live.right_used = false;
                            live.held.right = true;
                            live.slide = Some(Slide::Panel { from: pos, last: pos, on: false });
                            continue;
                        }
                    }
                    if pressed {
                        if live.grab.is_none() {
                            live.grab = Some(owner.clone());
                            if let Some(i) = geo.at(pos) {
                                self.used(win, i.slot);
                            }
                        }
                        if button == egui::PointerButton::Secondary {
                            live.right_used = false;
                            live.held.right = true;
                        }
                        // A click elsewhere closes what an app has popped up.
                        let open: Vec<String> = self.apps.running.iter().filter(|(n, r)| **n != owner && r.pictures.get(&win).is_some_and(|p| !p.over_at.is_empty() || p.typing)).map(|x| x.0.clone()).collect();
                        for a in open {
                            give(&a, Event::PointerMoved(pos));
                            give(&a, Event::PointerButton { pos, button, pressed: true, modifiers });
                            give(&a, Event::PointerButton { pos, button, pressed: false, modifiers });
                            give(&a, Event::PointerGone);
                        }
                    }
                    if pressed {
                        let under = self.guest_at(win, &owner, pos).filter(|_| !outer);
                        if live.guest_grab.is_none() {
                            live.guest_grab = under.as_ref().map(|k| self.guests[k].name());
                        }
                        if button == egui::PointerButton::Secondary {
                            live.slide = live.guest_grab.clone().map(|name| Slide::Box { name, host: owner.clone(), from: pos, left: Vec2::ZERO });
                        }
                        // The one that was left closes what it has popped up.
                        if let Some((old, over)) = live.guest.take().filter(|k| under.as_ref() != Some(k)).and_then(|k| self.guests.get(&k)).map(|g| (g.name(), g.has(pos))) {
                            // If something lies over it here, this isn't a click on it.
                            let pos = if over { pos2(crate::guests::FAR, crate::guests::FAR) } else { pos };
                            for pressed in [true, false] {
                                give(&old, Event::PointerButton { pos, button, pressed, modifiers });
                            }
                            give(&old, Event::PointerGone);
                        }
                        live.guest = under;
                    }
                    if let Some(g) = &live.guest_grab {
                        give(g, Event::PointerButton { pos, button, pressed, modifiers });
                    }
                    let to = live.grab.clone().unwrap_or(owner.clone());
                    let used = button == egui::PointerButton::Secondary && !pressed && live.right_used;
                    let pos = if used { pos2(crate::guests::FAR, crate::guests::FAR) } else { pos };
                    if !to.is_empty() {
                        if used {
                            // It was the leader of a hotkey, so it is no click.
                            give(&to, Event::PointerMoved(pos));
                        }
                        give(&to, Event::PointerButton { pos, button, pressed, modifiers });
                        live.seen.insert(to.clone());
                    }
                    if !pressed {
                        if button == egui::PointerButton::Secondary {
                            live.held.right = false;
                            live.slide = None;
                        }
                        if self.carry.is_some() && !owner.is_empty() && owner != to {
                            // What is let go over another app is for that one.
                            give(&owner, Event::PointerMoved(pos));
                            give(&owner, Event::PointerButton { pos, button, pressed, modifiers });
                            live.seen.insert(owner);
                        }
                        if !ctx.input(|i| i.pointer.any_down()) {
                            live.guest_grab = None;
                            live.grab = None;
                        }
                    }
                }
                Event::PointerGone => {
                    live.at = None;
                    for a in std::mem::take(&mut live.seen) {
                        give(&a, Event::PointerGone);
                    }
                }
                Event::MouseWheel { .. } | Event::Zoom(_) => {
                    self.live.insert(win, live);
                    let l = &self.live[&win];
                    let owner = l.at.map(|p| self.owner(&ctx, geo, p)).unwrap_or_default();
                    live = self.live.remove(&win).unwrap();
                    if owner.is_empty() {
                        if let Event::MouseWheel { delta, unit, .. } = e {
                            let by = delta * if unit == egui::MouseWheelUnit::Line { 40.0 } else { 1.0 };
                            self.live.insert(win, live);
                            self.wheel(win, by);
                            live = self.live.remove(&win).unwrap();
                        }
                    } else {
                        // It scrolls in a box only after a click into it, so that a page or a canvas never gets stuck there.
                        // What is drawn on all of a canvas leaves it to that, unless it has a use for it.
                        let lets = |k: &crate::guests::Key| self.guests.get(k).and_then(|g| self.apps.running.get(&g.app)?.pictures.get(&g.win)).is_some_and(|p| p.lets);
                        let k = live.at.and_then(|p| self.guest_at(win, &owner, p)).filter(|k| live.guest.as_ref() == Some(k) && !lets(k));
                        give(&k.map_or(owner, |k| self.guests[&k].name()), e);
                    }
                }
                Event::Touch { .. } => {
                    let owner = live.grab.clone().unwrap_or(owner.unwrap());
                    if let Some(g) = &live.guest_grab {
                        give(g, e.clone());
                    }
                    give(&owner, e);
                }
                Event::Key { key, physical_key, pressed, repeat, modifiers } => {
                    self.repeats = (pressed && repeat).then_some(key);
                    let lead = physical_key == Some(Key::Backtick) || key == Key::Backtick || key == Key::Escape;
                    // In the search of a cheat sheet, Esc leaves it, and what is pressed together with these keys is looked for.
                    let listens = live.types_in.and_then(|at| live.sheets.get(&at)).is_some_and(|p| p.listens());
                    let leads = !shell_types || live.palette.is_none() && live.types_in.is_some() && (key == Key::Escape || listens);
                    // Alt before it asks for a new page or canvas.
                    if lead && leads && !modifiers.ctrl && !modifiers.command && !modifiers.shift {
                        if pressed {
                            if !live.leads.iter().any(|l| l.key == key) {
                                live.leads.push(Lead { key, physical: physical_key, since: time, used: false });
                            }
                            if key == Key::Escape { live.held.esc = true } else { live.held.vkc0 = true }
                            continue;
                        }
                        if let Some(n) = live.leads.iter().position(|l| l.key == key) {
                            let l = live.leads.remove(n);
                            if key == Key::Escape { live.held.esc = false } else { live.held.vkc0 = false }
                            let itself = !l.used && time - l.since < LEAD;
                            if let Some(at) = live.types_in.filter(|_| itself) {
                                if key != Key::Escape {
                                    live.sheets.entry(at).or_default().typed(key.symbol_or_name());
                                } else if !modifiers.alt {
                                    crate::sheet::leave(&ctx, win, at);
                                    self.later(move |s| s.escape(win));
                                }
                            } else if itself {
                                // Nothing else was done with it, so it is itself.
                                let mut e = |pressed| give(&focus_app, Event::Key { key: l.key, physical_key: l.physical, pressed, repeat: false, modifiers });
                                e(true);
                                e(false);
                                if key != Key::Escape && typing(self, &focus_app) {
                                    give(&focus_app, Event::Text(key.symbol_or_name().into()));
                                }
                                if key == Key::Escape && !modifiers.alt {
                                    self.later(move |s| s.escape(win));
                                }
                            }
                            continue;
                        }
                    }
                    if lead && pressed && live.leads.iter().any(|l| l.key == key) {
                        continue;
                    }
                    if live.held.any() {
                        if pressed && !lead {
                            live.leads.iter_mut().for_each(|l| l.used = true);
                            let held = live.held;
                            self.live.insert(win, live);
                            let did = self.sheet_hears(win, keys::Pressed { key, physical: physical_key, with: modifiers, leads: held }) || self.key(win, key, physical_key, modifiers, held);
                            live = self.live.remove(&win).unwrap();
                            live.right_used |= held.right && did;
                        }
                        continue;
                    }
                    if shell_types {
                        continue;
                    }
                    if out.contains_key(&focus_app) {
                        out.get_mut(&focus_app).unwrap().1.push(Event::Key { key, physical_key, pressed, repeat, modifiers });
                    } else if pressed {
                        self.live.insert(win, live);
                        self.key(win, key, physical_key, modifiers, Leads::default());
                        live = self.live.remove(&win).unwrap();
                    }
                }
                Event::Text(ref s) if live.held.any() && (s == "`" || live.leads.iter().any(|l| l.used) || live.held.vkc0) => (),
                Event::ModifiersChanged(m) => {
                    let was = std::mem::replace(&mut live.modifiers, m);
                    if m.alt && !was.alt && live.held.esc {
                        live.leads.iter_mut().for_each(|l| l.used = true);
                        live.sheet = true;
                    }
                    if !m.alt && std::mem::take(&mut live.sheet) {
                        self.later(move |s| s.run("", "cheat-sheet", Args::default(), None));
                    }
                    // Shift with Ctrl, Alt or the system's key, or with a mouse button held, isn't a tap either.
                    let more = m.ctrl || m.alt || m.command || m.mac_cmd || down || live.system;
                    if more || m.shift != was.shift {
                        self.live.insert(win, live);
                        self.tap(win, if more { tmec::Key::Other } else if m.shift { tmec::Key::Down } else { tmec::Key::Up }, time, shell_types);
                        live = self.live.remove(&win).unwrap();
                    }
                    for a in out.values_mut() {
                        a.1.push(Event::ModifiersChanged(m));
                    }
                }
                Event::Text(_) | Event::Ime(_) | Event::Copy | Event::Cut | Event::Paste(_) => {
                    if !shell_types {
                        if let Some(k) = live.guest.clone().filter(|_| matches!(e, Event::Text(_) | Event::Paste(_)) && typing(self, &focus_app)) {
                            self.guest_typed(&k);
                        }
                        give(&focus_app, e);
                    }
                }
                Event::WindowFocused(on) => {
                    if !on {
                        // Keys that are let go elsewhere.
                        live.leads.clear();
                        live.held = Leads::default();
                        live.sheet = false;
                        live.system = false;
                        live.pull = None;
                    }
                    for a in out.values_mut() {
                        a.1.push(Event::WindowFocused(on));
                    }
                }
                _ => (),
            }
        }
        self.live.insert(win, live);
    }

    /// Shift, tapped, turns tiling mode on and off. Esc with Alt shows the hotkeys.
    fn tap(&mut self, win: Win, key: tmec::Key, time: f64, types: bool) {
        let all = self.contexts(win);
        // The text of a page or a box is itself what is tiled. But whoever is just writing it had a capital letter in mind.
        let page = all.contains("boxcore:caret-in-stak") && self.live.get(&win).is_some_and(|l| time - l.wrote > PAUSE);
        let types = types || all.contains("core:text-field") && !page;
        if let Some(k) = self.work(win) {
            if k.tap.step(key, time) && !types {
                let on = k.focus.and_then(|s| k.inner.get(&s)).map(|i| (i.now().app.clone(), i.now().kind.clone(), i.now().area));
                if !k.hand.bullets && let Some((app, kind, area)) = on && self.apps.manifest(&app).is_some_and(|m| m.area(&kind).is_some_and(|a| a.tiles)) {
                    self.run(&app, "tiling", Args::default(), Some(area));
                    return;
                }
                let k = self.work(win).unwrap();
                k.hand.bullets = !k.hand.bullets;
                k.hand.menu = None;
            }
        }
    }

    /// Esc by itself: out of whatever is open.
    fn escape(&mut self, win: Win) {
        if let Some(k) = self.live.get_mut(&win).and_then(|l| l.guest.take()) && let Some(g) = self.guests.get(&k).filter(|g| g.here) {
            // What is drawn on ends by itself, once there is nothing else that Esc ends there.
            if g.eye.is_some() && let Some(l) = self.live.get_mut(&win) {
                l.guest = Some(k);
            }
            return;
        }
        if let Some(k) = self.work(win) {
            if k.hand.bullets || k.hand.menu.is_some() {
                k.hand.bullets = false;
                k.hand.menu = None;
            }
        }
        self.carry = None;
        if self.window(win).is_some_and(|w| w.popup) {
            self.close_window(win);
        }
    }

    /// An inner area was used: the panels of its app are about it from now on.
    pub fn used(&mut self, win: Win, slot: Id) {
        self.front = win;
        let Some(k) = self.work(win) else { return };
        k.focus = Some(slot);
        if let Some(a) = k.group_of(slot).and_then(|g| k.apps.get_mut(&g)) {
            a.now_mut().last = Some(slot);
        }
    }

    /// What is carried comes from another program. The system shows it beside the mouse already.
    pub(crate) fn from_outside(&self) -> bool {
        self.outside.is_some()
    }

    /// Whether the mouse is held by an app, or over something that has popped up: then it has nothing to do with edges.
    pub(crate) fn mouse_is_elsewhere(&self, ctx: &Context, geo: &Geo) -> bool {
        let Some(l) = self.live.get(&geo.win) else { return true };
        if self.carry.is_some() || l.palette.is_some() || l.grab.as_ref().is_some_and(|g| !g.is_empty()) {
            return true;
        }
        let held = self.window(geo.win).is_some_and(|w| w.now().hand.held.is_some());
        let Some(at) = l.at else { return !held };
        if held {
            return false;
        }
        // The shell's own controls, unless bullets lie on them.
        let bullets = self.window(geo.win).is_some_and(|w| w.now().hand.bullets);
        // The line between two areas goes before what lies at their edges.
        let p = at - geo.work.min;
        let line = geo.placed.lines.iter().any(|l| l.rect.expand(2.0).contains(p.x, p.y));
        let control = !bullets && !line && (l.covers.iter().any(|c| c.contains(at)) || ctx.egui_is_using_pointer());
        control || !geo.work.contains(at) || ctx.layer_id_at(at).is_some_and(|l| l.order > egui::Order::Middle) || self.apps.running.values().any(|r| r.pictures.get(&geo.win).is_some_and(|p| p.over_at.iter().any(|o| o.contains(at))))
    }

    /// A section that was just brought in or looked for is lit for a moment.
    pub(crate) fn flash(&mut self, win: Win, _area: Area, name: &str) {
        if let Some(l) = self.live.get_mut(&win) {
            l.lit = Some((name.to_string(), l.time));
        }
    }

    pub(crate) fn lit(&self, ui: &Ui, win: Win, name: &str) -> f32 {
        let Some((n, since)) = self.live.get(&win).and_then(|l| l.lit.as_ref()) else { return 0.0 };
        let left = 1.0 - (ui.input(|i| i.time) - since) / 0.7;
        if n != name || left <= 0.0 {
            return 0.0;
        }
        ui.ctx().request_repaint();
        left as f32
    }

    /// Scrolls a division until a section can be seen.
    pub(crate) fn scroll_to(&mut self, win: Win, group: Id, slot: Option<Id>, edge: Edge, n: usize, name: &str) {
        let Some(l) = self.live.get(&win) else { return };
        let sides = match slot { Some(s) => l.geo.slot(s).map(|g| &g.sides), None => l.geo.group(group).map(|g| &g.sides) };
        let Some(d) = sides.and_then(|s| s.iter().find(|s| s.edge == edge)).and_then(|s| s.divisions.iter().find(|d| d.n == n)) else { return };
        let Some(x) = d.sections.iter().find(|x| x.name == name) else { return };
        let r = x.head.map_or(x.body, |h| h.union(x.body));
        let (from, to, a, b) = if edge.upright() { (d.body.min.y, d.body.max.y, r.min.y, r.max.y) } else { (d.body.min.x, d.body.max.x, r.min.x, r.max.x) };
        let by = if a < from { a - from } else if b > to { (b - to).min(a - from) } else { 0.0 };
        let new = (d.scroll + by).max(0.0);
        if let Some(d) = self.division(win, group, slot, edge, n) {
            d.scroll = new;
        }
    }

    /// The line between two divisions is dragged: one gets what the other loses.
    pub(crate) fn share(&mut self, win: Win, group: Id, slot: Option<Id>, edge: Edge, sizes: [(usize, f32); 2]) {
        for (n, size) in sizes {
            if let Some(d) = self.division(win, group, slot, edge, n) {
                d.size = size;
            }
        }
        self.sized();
    }

    /// The edges that divide a window aren't where they were painted. It is painted once more with them, in the same frame:
    /// they would be behind the mouse otherwise.
    pub(crate) fn sized(&mut self) {
        self.sized = true;
        self.changed();
    }

    /// The handle of a panel is dragged. `to`: how much room its divisions have now, of those whose size isn't fixed. They
    /// share it as they did when the drag began, when they had the sizes `were`. Near to the edge, the panel closes.
    pub(crate) fn pull(&mut self, win: Win, group: Id, slot: Option<Id>, edge: Edge, were: &[(usize, f32)], to: f32) {
        let Some(p) = self.panels(win, group, slot) else { return };
        let side = p.side_mut(edge);
        if (to >= crate::layout::SHUT) != side.is_open() {
            side.turn(!side.is_open());
        }
        if side.is_open() {
            let sum: f32 = were.iter().map(|w| w.1).sum::<f32>().max(1.0);
            for (n, size) in were {
                if let Some(d) = side.divisions.get_mut(*n) {
                    d.size = (size * to / sum).max(crate::layout::least(edge));
                }
            }
        }
        self.sized();
    }

    /// Whether something would be drawn anew.
    pub fn busy(&self) -> bool {
        !self.apps.done() || !self.later.borrow().is_empty()
    }

    pub fn picture_texts(&self, win: Win) -> Vec<(String, Rect)> {
        self.apps.running.values().filter_map(|r| r.pictures.get(&win)).flat_map(|p| p.texts.iter().cloned()).chain(self.guest_texts(win)).collect()
    }
}

/// Keys that are only held for others.
fn modifier(k: Key) -> bool {
    use Key::*;
    matches!(k, ShiftLeft | ShiftRight | ControlLeft | ControlRight | AltLeft | AltRight | SuperLeft | SuperRight)
}

/// Puts an app into a group that has nothing yet, or something that nobody needs.
pub(crate) fn fill(k: &mut Work, group: Id, tab: AppTab, inner: Inner) {
    let panes = k.surface.group[&group].panes.leaves();
    let slot = panes.first().and_then(|p| k.surface.pane.get(p)).and_then(|p| p.line.leaves().first().copied());
    let slot = match slot {
        Some(s) if k.surface.slot.contains_key(&s) => s,
        _ => {
            let (p, s) = (k.surface.new_id(), k.surface.new_id());
            k.surface.group.get_mut(&group).unwrap().panes = Tiling::single(p);
            k.surface.pane.insert(p, tmec::Pane { line: Tiling::single(s), sizing: tmec::Sizing::Even });
            k.surface.slot.insert(s, tmec::Slot { holds: tmec::Holds::Nothing, tall: 0.0, look: s });
            s
        }
    };
    k.apps.insert(group, AppArea { tabs: vec![AppTab { last: Some(slot), stash: None, ..tab }], ..Default::default() });
    k.inner.insert(slot, inner);
    k.focus = Some(slot);
}

/// Whether a state has all that is asked for: the part that shows "a.md" at line 9 is the one for "a.md".
fn has_all(has: &Value, ask: &Value) -> bool {
    match ask {
        Value::Null => true,
        Value::Object(o) => o.iter().all(|(k, v)| has.get(k) == Some(v)),
        v => has == v,
    }
}
