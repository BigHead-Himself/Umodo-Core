//! The hand-over contract between the shell and an app.
//!
//! Coordinates are logical pixels with the origin at the top left of the
//! view. Colours are premultiplied sRGB, as egui produces them.

use serde::{Deserialize, Serialize};

/// Version of this contract. An app says which one it speaks in `Hello`.
pub const PROTOCOL: u32 = 1;

/// One rectangle that an app draws: the content of an internal area, or the
/// body of a panel section.
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Debug, Serialize, Deserialize)]
pub struct ViewId(pub u64);

/// Shell to app.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub enum ToApp {
    Frame(FrameIn),
    /// The app is no longer shown anywhere and should end.
    Quit,
}

/// What changed for the app since the last message. Views that did not
/// change and received no input are left out.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct FrameIn {
    pub seq: u64,
    /// Seconds since the shell started.
    pub time: f64,
    pub dark: bool,
    pub font_size: f32,
    pub views: Vec<ViewIn>,
    /// Views that no longer exist.
    pub gone: Vec<ViewId>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ViewIn {
    pub id: ViewId,
    /// The kind of internal area, as named in the app's manifest. For a panel section, "section".
    pub kind: String,
    pub title: String,
    pub section: bool,
    pub size: [f32; 2],
    /// Physical pixels per logical pixel.
    pub scale: f32,
    /// Whether keys go to this view.
    pub focused: bool,
    pub mods: Mods,
    pub events: Vec<Event>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Mods {
    pub alt: bool,
    pub ctrl: bool,
    pub shift: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Event {
    PointerMoved([f32; 2]),
    /// `button`: 0 primary, 1 secondary, 2 middle.
    PointerButton { pos: [f32; 2], button: u8, pressed: bool, mods: Mods },
    PointerGone,
    /// `lines` tells whether `delta` counts lines or logical pixels.
    Wheel { delta: [f32; 2], lines: bool, mods: Mods },
    /// `key` is the name of the key, such as "A", "Enter" or "ArrowLeft".
    Key { key: String, pressed: bool, repeat: bool, mods: Mods },
    Text(String),
    Copy,
    Cut,
    Paste(String),
}

/// App to shell.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub enum FromApp {
    Hello { protocol: u32, name: String },
    Frame(FrameOut),
    /// A line for the log of the shell.
    Note(String),
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct FrameOut {
    /// The last `FrameIn` the app had seen when it drew this.
    pub seq: u64,
    /// Applied before the views are drawn.
    pub textures: Vec<TextureUpdate>,
    /// Only the views that were drawn again.
    pub views: Vec<ViewOut>,
    /// Text the user copied.
    pub copy_text: Option<String>,
    /// How long the app took to draw, in microseconds.
    pub draw_micros: u32,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ViewOut {
    pub id: ViewId,
    pub meshes: Vec<Mesh>,
    pub cursor: Cursor,
}

/// Bytes per vertex in `Mesh::vertices`: position (two f32), texture
/// coordinate (two f32), colour (four u8). Little-endian.
pub const VERTEX_BYTES: usize = 20;

/// Textured triangles with one clip rectangle.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Mesh {
    /// x, y, width, height.
    pub clip: [f32; 4],
    pub texture: u64,
    #[serde(with = "serde_bytes")]
    pub vertices: Vec<u8>,
    /// Three u32 per triangle, little-endian.
    #[serde(with = "serde_bytes")]
    pub indices: Vec<u8>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct TextureUpdate {
    pub id: u64,
    pub change: TextureChange,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub enum TextureChange {
    /// The whole texture, or with `pos` a part of it. Four bytes per pixel.
    Set {
        size: [u32; 2],
        pos: Option<[u32; 2]>,
        /// Smooth scaling; otherwise nearest pixel.
        linear: bool,
        #[serde(with = "serde_bytes")]
        rgba: Vec<u8>,
    },
    Free,
}

/// The pointer shape an app asks for while the pointer is over a view.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Cursor {
    #[default]
    Default,
    Hand,
    Text,
    Grab,
    Grabbing,
    ResizeHorizontal,
    ResizeVertical,
    Crosshair,
    NotAllowed,
}
