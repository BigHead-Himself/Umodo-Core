//! What the shell and an app that draws by itself say to each other.

use egui::{CursorIcon, Event, Key, Modifiers, OutputCommand, Rect, Vec2};
use epaint::{ImageDelta, Mesh, TextureId};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use umodo_sdk::{Area, Follow, Hello, Load, Look, Manifest, Opened, Part, Run, Say, Win};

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
    Run(Run),
    /// Something changed that apps can follow: "settings", "umodex", "file".
    Event { name: String, #[serde(with = "umodo_sdk::json_text")] with: Value },
    /// What an area follows from now on, or what is chosen there now.
    Follow { area: Area, what: Follow },
    /// The answer to a call.
    Answer { call: u64, #[serde(with = "umodo_sdk::json_text")] with: Value, error: Option<String> },
    /// Say what the area has to be saved with.
    Save(Area),
    Stop,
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
    /// It lies on a canvas: which place of its own, from left to right and from top to bottom, is at its left upper corner, and how
    /// much larger than life it is.
    #[serde(default)]
    pub eye: Option<[f64; 3]>,
    /// It is only looked at: whoever shows it in a box has the mouse, as [`Embed::still`] says.
    #[serde(default)]
    pub still: bool,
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
    /// Another program has carried it here, and lets it go now.
    #[serde(default)]
    pub let_go: bool,
    /// Say where all texts are, for tests.
    pub texts: bool,
    /// Whether the key left of 1 is held.
    #[serde(default)]
    pub vkc0: bool,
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
    #[serde(with = "umodo_sdk::json_text")]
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
    #[serde(with = "umodo_sdk::json_text")]
    pub whole: Value,
    /// Before which of the meshes it is painted.
    pub at: usize,
    /// The names of others beside it: what is chosen in one of them shows here.
    #[serde(default)]
    pub follows: Vec<String>,
    /// It is drawn on all of a canvas, which pans and zooms without it: where the canvas looks, as in [`Place::eye`]. It is never
    /// painted larger or smaller then, and has the keyboard as long as it isn't still.
    #[serde(default)]
    pub eye: Option<[f64; 3]>,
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
    /// What is under the pointer leaves the wheel, and drags with the right button, to what is around it.
    #[serde(default)]
    pub lets: bool,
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
    Saved { area: Area, #[serde(with = "umodo_sdk::json_text")] state: Value },
    /// Something is asked of a service.
    Call { call: u64, what: String, #[serde(with = "umodo_sdk::json_text")] with: Value },
    /// It is gone, and why.
    Gone(String),
}

