//! What Umodo and an app say to each other, whoever draws.

use serde::de::DeserializeOwned;
use serde::{Deserialize, Deserializer, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;

/// A window of the shell.
pub type Win = u64;
/// An inner area that is open somewhere. It keeps its number wherever it is moved.
pub type Area = u64;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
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
#[serde(default)]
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
    /// What one app is drawn with.
    pub fn of(&self, app: &str) -> Look {
        Look { files: self.own.get(app).unwrap_or(&self.files).clone(), light: self.light, own: BTreeMap::new(), keys: self.keys, tips: self.tips.clone(), still: self.still }
    }
}

/// Something that is chosen in an area.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Chosen {
    /// What it is: "image", "note", "doo"…
    pub kind: String,
    /// What Umodo knows it by. For a file, its path.
    pub id: String,
    pub title: String,
}

/// What an area shows that can follow others.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub enum Follow {
    /// What is chosen in the area of its app that was used last, wherever that is.
    #[default]
    Last,
    /// What it shows already, whatever is chosen elsewhere: nobody has linked it, or somebody has taken its links away.
    Nothing,
    /// What is chosen in this area, of this app. If it is linked to several, it is the one that was used last.
    Area { area: Area, app: String, what: Vec<Chosen> },
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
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

/// What is dragged from one place to another.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Load {
    /// "files", "text", "area", "hotkey", "doo"…
    pub kind: String,
    pub icon: String,
    pub text: String,
    pub items: Vec<String>,
    #[serde(with = "crate::json_text")]
    pub with: Value,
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
    Hotkeys { when: String, all: Vec<(String, String, crate::cx::Args)> },
    /// A line about what happened. With a command, it can be taken back.
    Toast { icon: String, text: String, undo: Option<(String, crate::cx::Args)> },
    /// A line over the windows of all programs, or what becomes of one that is there.
    Note(Note),
    /// What the tips bar says now.
    Tip(String),
    /// What the tips bar of this app shows now, in place of its hotkeys. Nothing in it: the hotkeys again.
    TipsBar(TipsBar),
    /// The contexts that hold now, of those that the app has.
    Contexts(Vec<String>),
    /// Runs a command, of another app or of the shell ("").
    Run { app: String, command: String, args: crate::cx::Args },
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
    OverInput(#[serde(deserialize_with = "known")] Vec<Input>),
}

/// A window over the screen, for an app that draws there. It has the panels of one of its areas, closed at first and later as
/// they were left, the tips bar and what pops up. Everywhere else it is see-through, and the mouse goes to what lies below.
///
/// The app is told with an event "over" which area that is (`area`), whether the keys are for a field or a menu of it (`keys`),
/// and which part of the screen no panel lies over (`clear`: left, top, right and bottom, in pixels of the desktop). It is told
/// "over-tips" when somebody puts the tips bar away. What holds there is its context "over-screen", for commands and keys that
/// are only for that.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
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
    /// The area itself is shown there too, with nothing behind it. Otherwise only its panels are: the app draws the rest itself.
    pub shows: bool,
    /// The left button drags it to another place. The app is told "over-moved" with what it covers then (`at`).
    pub moves: bool,
    /// Where the area itself takes the mouse, in pixels of the desktop.
    pub takes: Vec<[i32; 4]>,
}

impl Over {
    /// On Windows, the class of the window that takes the mouse wherever something is shown there. An app that catches the mouse
    /// itself leaves it alone while this is what lies under it.
    pub const CLASS: &str = "UmodoOver";
}

/// A line over the windows of all programs, for an app that has something to say while another program is used. The mouse passes
/// through it.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Note {
    /// It takes the place of the one of this app that had the same name.
    pub name: String,
    pub icon: String,
    /// Nothing in it: the one with this name goes.
    pub text: String,
    /// How long it is there. None: until it is taken back.
    pub seconds: Option<f32>,
    /// It is in the lower right corner of the screen, and not beside the mouse.
    pub corner: bool,
}

/// What the tips bar shows of an app: what can be done at this moment, the likeliest first, and what is measured, at its
/// right end.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct TipsBar {
    /// What is pressed or done with the mouse, and what comes of it: "Drag", "Moves what is selected".
    pub does: Vec<(String, String)>,
    pub read: Vec<Reading>,
}

/// Something that is measured, as the length of a curve, or the color under the pointer.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Reading {
    pub name: String,
    pub value: String,
    /// The widest that the value can be, so that nothing moves while it changes.
    pub room: String,
    /// A field of this color is beside it.
    pub color: Option<[u8; 3]>,
    pub about: String,
}

/// Those of a list that this version knows. The others are left out.
pub(crate) fn known<'de, D: Deserializer<'de>, T: DeserializeOwned>(d: D) -> Result<Vec<T>, D::Error> {
    Ok(Vec::<Value>::deserialize(d)?.into_iter().filter_map(|v| serde_json::from_value(v).ok()).collect())
}

/// Something that was done with the keys or the mouse. On a board, places are measured from its corner. An app that catches them
/// itself and hands on what isn't its own says pixels of the desktop.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
#[non_exhaustive]
pub enum Input {
    Move([f32; 2]),
    /// The button: "left", "right", "middle", "back", "forward".
    Button { at: [f32; 2], button: String, down: bool, held: Held },
    /// A key by its name, as in hotkeys: "A", "Enter", "ArrowLeft".
    Key { key: String, down: bool, held: Held },
    Text(String),
    /// How far what is there would scroll: one notch of the wheel is 40.
    Wheel([f32; 2], Held),
    /// Two fingers on a touchpad or a screen: what is there is to be so many times as large.
    Pinch(f32),
    /// Others of these are held than before.
    Held(Held),
    Copy,
    Cut,
    Paste(String),
    /// The mouse is somewhere else now.
    Gone,
}

/// Which of them are held.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Held {
    pub ctrl: bool,
    pub shift: bool,
    pub alt: bool,
}
