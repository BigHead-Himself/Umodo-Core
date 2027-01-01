//! What the shell and an app say to each other.

use crate::manifest::Manifest;
use egui::{CursorIcon, Event, Key, Modifiers, OutputCommand, Rect, Vec2};
use epaint::{ImageDelta, Mesh, TextureId};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;

/// A window of the shell.
pub type Win = u64;
/// An inner area that is open somewhere. It keeps its number wherever it is moved.
pub type Area = u64;

/// What an app gets.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub enum ToApp {
    /// The first message.
    Hello(Hello),
    Look(Look),
    /// An inner area is there from now on, with what it was saved with.
    Open(Opened),
    Close(Area),
    Frame(Frame),
    /// A command, from a hotkey, a menu or another app.
    Run(crate::app::Run),
    /// Something changed that apps can follow: "settings", "umodex", "file".
    Event { name: String, #[serde(with = "crate::json_text")] with: Value },
    /// What an area follows from now on, or what is chosen there now.
    Follow { area: Area, what: Follow },
    /// The answer to a call.
    Answer { call: u64, #[serde(with = "crate::json_text")] with: Value, error: Option<String> },
    /// Say what the area has to be saved with.
    Save(Area),
    Stop,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Hello {
    /// The main folder.
    pub folder: String,
    /// Where the app may keep what is its own.
    pub own: String,
    /// The space in which things are, if one is open.
    pub space: String,
    /// The time to go by instead of the clock, as "2026-11-18T14:30": pictures of the same data then look the same on any day.
    pub now: Option<String>,
    pub look: Look,
    /// No GPU, no waiting: every frame is wanted whole.
    pub quiet: bool,
    /// It is used with fingers on a small page.
    pub touch: bool,
}

/// The theme: the files it is made of, the last one on top, as JSON.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Look {
    pub files: Vec<String>,
    pub light: bool,
    /// The files of single apps that have a look of their own.
    pub own: BTreeMap<String, Vec<String>>,
    /// Programs that are used with many hotkeys show them in their buttons.
    #[serde(default)]
    pub keys: bool,
    /// How much tooltips say: "full", "short" or "off".
    #[serde(default)]
    pub tips: String,
    /// Nothing moves by itself: it is at once where it goes to.
    #[serde(default)]
    pub still: bool,
}

impl Look {
    /// Sets how tooltips, buttons and movements are in a program, after its theme. `many`: it is used with many hotkeys.
    pub fn set(&self, ctx: &egui::Context, many: bool) {
        metalcore::theme::keep_still(ctx, self.still);
        metalcore::button::show_keys(ctx, self.keys && many);
        metalcore::tip::say(ctx, match self.tips.as_str() { "short" => metalcore::tip::Say::Short, "off" => metalcore::tip::Say::Off, _ => metalcore::tip::Say::Full });
    }

    /// What one app is drawn with.
    pub fn of(&self, app: &str) -> Look {
        Look { files: self.own.get(app).unwrap_or(&self.files).clone(), light: self.light, own: BTreeMap::new(), keys: self.keys, tips: self.tips.clone(), still: self.still }
    }
}

/// Something that is chosen in an area.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Chosen {
    /// What it is: "image", "note", "doo"…
    pub kind: String,
    /// What Umodo knows it by. For a file, its path.
    pub id: String,
    pub title: String,
}

/// What an area shows that can follow others.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub enum Follow {
    /// What is chosen in the area of its app that was used last, wherever that is.
    #[default]
    Last,
    /// What it shows already, whatever is chosen elsewhere: nobody has linked it, or somebody has taken its links away.
    Nothing,
    /// What is chosen in this area, of this app. If it is linked to several, it is the one that was used last.
    Area { area: Area, app: String, what: Vec<Chosen> },
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Opened {
    pub area: Area,
    pub kind: String,
    #[serde(with = "crate::json_text")]
    pub state: Value,
}

/// Which part of an area is to be drawn.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Part {
    Main,
    Section(String),
    /// What the section has at the right of its header.
    Head(String),
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Place {
    /// For a section of a panel of the app as a whole, the area that was used last.
    pub area: Area,
    /// The area that was there first, if this one took its place. The panels beside it go on with what they remember of it.
    #[serde(default)]
    pub since: Area,
    pub kind: String,
    pub part: Part,
    pub rect: Rect,
    /// What can be seen of it.
    pub clip: Rect,
    /// It has the keyboard.
    pub focus: bool,
    /// How much of its first row belongs to the icons in the corners, at the left and at the right.
    pub room: [f32; 2],
    /// A section that has an area for itself: what doesn't fit into it scrolls.
    #[serde(default)]
    pub alone: bool,
    /// A section of a panel at the top or at the bottom: it has width to spare, and little height.
    #[serde(default)]
    pub flat: bool,
}

/// One frame of one window.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Frame {
    pub window: Win,
    pub n: u64,
    pub size: Vec2,
    pub ppp: f32,
    pub time: f64,
    pub focused: bool,
    pub max_texture: usize,
    pub events: Vec<Event>,
    pub places: Vec<Place>,
    /// What the mouse carries, from any app.
    pub drag: Option<Load>,
    /// Say where all texts are, for tests.
    pub texts: bool,
    /// Whether the key left of 1 is held.
    #[serde(default)]
    pub vkc0: bool,
}

/// What is dragged from one place to another.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Load {
    /// "files", "text", "area", "hotkey", "doo"…
    pub kind: String,
    pub icon: String,
    pub text: String,
    pub items: Vec<String>,
    #[serde(with = "crate::json_text")]
    pub with: Value,
}

/// Triangles, and the part of the window they are cut to.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Cut {
    pub clip: Option<Rect>,
    pub mesh: Mesh,
}

/// A part of an app that another one, or the same, shows in one of its boxes. The shell opens it, gives it its input, and
/// paints it at its place among what the app draws.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Embed {
    /// The area that shows it, and a name for it there. As long as both stay, it is the same one.
    pub area: Area,
    pub key: String,
    pub app: String,
    pub kind: String,
    /// One of its sections instead of the area itself.
    pub section: String,
    #[serde(with = "crate::json_text")]
    pub state: Value,
    pub rect: Rect,
    pub clip: Rect,
    /// How large a point of it is: 0.5 when a canvas is seen at half its size.
    pub scale: f32,
    /// It only shows: the mouse passes through.
    pub still: bool,
    /// It isn't part of what shows it, only there for now.
    pub faint: bool,
    /// The area that has jumped into it. 0: none.
    pub from: Area,
    /// The box holds a whole app area, of which this is one: `{"app": …, "areas": …}`. The first of them says so.
    #[serde(with = "crate::json_text")]
    pub whole: Value,
    /// Before which of the meshes it is painted.
    pub at: usize,
}

/// What an app gives back for a frame.
#[derive(Clone, Default, Serialize, Deserialize)]
pub struct Drawn {
    pub window: Win,
    pub n: u64,
    pub base: Vec<Cut>,
    /// What pops up over everything else in the window.
    pub over: Vec<Cut>,
    /// Where that is, the topmost last. The mouse belongs to the app there.
    pub over_at: Vec<Rect>,
    pub set: Vec<(TextureId, ImageDelta)>,
    pub free: Vec<TextureId>,
    /// How much room the sections took.
    pub used: Vec<(Area, Part, Vec2)>,
    /// What is left of the wheel after the app has used it.
    pub wheel: Vec2,
    pub cursor: CursorIcon,
    /// What is under the pointer takes a finger's drag at once, instead of scrolling.
    pub drags: bool,
    pub ime: Option<(Rect, Rect)>,
    pub commands: Vec<OutputCommand>,
    /// In how many seconds the next frame is wanted, however little happens.
    pub next: f64,
    /// A text field has the keyboard.
    pub typing: bool,
    /// Keys that the app had no use for.
    pub keys: Vec<(Key, Modifiers)>,
    pub texts: Vec<(String, Rect)>,
    pub says: Vec<Say>,
    /// Parts of apps in its boxes.
    pub embeds: Vec<Embed>,
}

/// What the shell gets.
#[derive(Clone, Serialize, Deserialize)]
pub enum FromApp {
    Ready(Box<Manifest>),
    Drawn(Box<Drawn>),
    /// Something changed without input, and the app wants to draw.
    Wake,
    Say(Say),
    Saved { area: Area, #[serde(with = "crate::json_text")] state: Value },
    /// Something is asked of a service.
    Call { call: u64, what: String, #[serde(with = "crate::json_text")] with: Value },
    /// It is gone, and why.
    Gone(String),
}

/// How something is opened.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum How {
    /// The one that is there already, or else a tab.
    #[default]
    Best,
    /// In place of the area that asks.
    Here,
    Tab,
    /// A new tab that isn't shown yet.
    Behind,
    Beside,
    Below,
    PopUp,
    Window,
}

/// What an app wants from the shell.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Say {
    /// What the tab of an area says.
    Title { area: Area, title: String, icon: String },
    /// Opens an area. An empty `app` means the one that says it.
    Open { app: String, kind: String, how: How, from: Option<Area>, #[serde(with = "crate::json_text")] state: Value },
    Close(Area),
    /// Turns the area into another kind of the same app.
    Become { area: Area, kind: String, #[serde(with = "crate::json_text")] state: Value },
    Focus(Area),
    /// Shows or hides a section of a panel; `None` turns it around.
    Section { area: Area, name: String, show: Option<bool> },
    /// Shows a section in a small window of its own, over the middle of the area. Once more, and that window is closed.
    Fly { area: Area, name: String, size: [f32; 2] },
    /// The panels of an area, with their sections, as a workspace is saved with them. Without `to`, the app is told how they
    /// are: an event "arrangement" with `area` and `ui`.
    Arrange { area: Area, #[serde(with = "crate::json_text")] to: Value },
    /// Hotkeys that aren't in the manifest, because somebody gave them to things of the app's own, such as searches: the keys, the
    /// command, and what it is given. They work where the context holds. Keys that end in " twice" have to be pressed twice, one
    /// right after the other. All of them at once, each time.
    Hotkeys { when: String, all: Vec<(String, String, crate::app::Args)> },
    /// A line about what happened. With a command, it can be taken back.
    Toast { icon: String, text: String, undo: Option<(String, crate::app::Args)> },
    /// What the tips bar says now.
    Tip(String),
    /// What the tips bar of this app shows now, in place of its hotkeys. Nothing in it: the hotkeys again.
    TipsBar(TipsBar),
    /// The contexts that hold now, of those that the app has.
    Contexts(Vec<String>),
    /// Runs a command, of another app or of the shell ("").
    Run { app: String, command: String, args: crate::app::Args },
    /// The mouse carries this from now on, until it is let go.
    Drag(Load),
    /// What the area is saved with has changed.
    Changed(Area),
    /// Puts a text on the clipboard.
    Copy(String),
    /// What is chosen in the area now, for those that follow it.
    Chosen { area: Area, what: Vec<Chosen> },
    /// The app draws over the screen, and its panels are to be there too, from now on or in another way than before. `None`: it
    /// doesn't any more.
    Over(Option<Over>),
    /// Keys, and the mouse beside what is shown there, in pixels of the desktop: for an app that catches them while it draws
    /// over the screen.
    OverInput(Vec<Event>),
}

/// A window over the screen, for an app that draws there. It has the panels of one of its areas, closed at first and later as
/// they were left, the tips bar and what pops up. Everywhere else it is see-through, and the mouse goes to what lies below.
///
/// The app is told with an event "over" which area that is (`area`), whether the keys are for a field or a menu of it (`keys`),
/// and which part of the screen no panel lies over (`clear`: left, top, right and bottom, in pixels of the desktop). It is told
/// "over-tips" when somebody puts the tips bar away. What holds there is its context "over-screen", for commands and keys that
/// are only for that.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Over {
    pub kind: String,
    #[serde(with = "crate::json_text")]
    pub state: Value,
    /// The part of the desktop that it covers, in pixels: left, top, right, bottom. And how many of them a point has.
    pub at: [i32; 4],
    pub scale: f32,
    /// Recordings of the screen leave it out.
    pub hidden: bool,
    /// What the tips bar says there, as `Say::TipsBar` does for the windows of the app. None: there is no tips bar.
    pub tips: Option<TipsBar>,
    /// Another number than before: it comes above all others that stay on top, as what the app has just brought there.
    pub raised: u32,
}

impl Over {
    /// On Windows, the class of the window that takes the mouse wherever something is shown there. An app that catches the mouse
    /// itself leaves it alone while this is what lies under it.
    pub const CLASS: &str = "UmodoOver";
}

/// What the tips bar shows of an app: what can be done at this moment, the likeliest first, and what is measured, at its
/// right end.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct TipsBar {
    /// What is pressed or done with the mouse, and what comes of it: "Drag", "Moves what is selected".
    pub does: Vec<(String, String)>,
    pub read: Vec<Reading>,
}

/// Something that is measured, as the length of a curve, or the color under the pointer.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Reading {
    pub name: String,
    pub value: String,
    /// The widest that the value can be, so that nothing moves while it changes.
    pub room: String,
    /// A field of this color is beside it.
    pub color: Option<[u8; 3]>,
    pub about: String,
}

