//! A sketch of version 2 of the hand-over contract: version 1 of
//! `umodo-sdk` (views in, triangles out) plus what borrowing needs.
//!
//! Additions, each used by a test:
//! - `ViewIn::params`: the borrower's configuration of a lent view (angle 2).
//! - `ViewIn::inputs` and `ViewOut::outputs`: typed ports, joined by links
//!   ("pickwhips") that the shell keeps (angles 2 and 4).
//! - `ViewOut::embeds`: a view of another app drawn inside this view's own
//!   picture, at a place in its z-order (angles 3 and 4).
//! - `ViewIn::live`, `Embed::live`: whether input may reach an embedded view
//!   ("look but don't touch" until a box is entered).
//! - `ViewIn::embeds_live`: which embeds have a picture, so the host can draw
//!   its fallback (angle 5).
//! - `ViewOut::keys`: the keys a view handles now, so the shell routes the
//!   others to the borrower without asking (angle 2).
//! - `ViewOut::state` / `ViewIn::restore`: an opaque saved state, so a view
//!   can be rebuilt after a crash or a move (angles 2, 4, 5).
//! - `ViewOut::marks`: test only; what the picture shows, in words.

use serde::{Deserialize, Serialize};
pub use umodo_sdk::protocol::{Cursor, Event, Mesh, Mods, TextureChange, TextureUpdate, VERTEX_BYTES, ViewId};

pub const PROTOCOL: u32 = 2;

/// A value on a port or in a parameter. Items are references (paths or ids),
/// never the data itself.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Value {
    None,
    Bool(bool),
    Num(f64),
    Text(String),
    Item(String),
    Items(Vec<String>),
}

impl Value {
    pub fn text(&self) -> Option<&str> {
        match self {
            Value::Text(s) | Value::Item(s) => Some(s),
            _ => None,
        }
    }
    pub fn num(&self) -> Option<f64> {
        match self {
            Value::Num(n) => Some(*n),
            _ => None,
        }
    }
    pub fn items(&self) -> Option<&[String]> {
        match self {
            Value::Items(v) => Some(v),
            _ => None,
        }
    }
}

pub type Params = Vec<(String, Value)>;

pub fn get<'a>(p: &'a Params, k: &str) -> Option<&'a Value> {
    p.iter().find(|(n, _)| n == k).map(|(_, v)| v)
}

pub fn set(p: &mut Params, k: &str, v: Value) {
    match p.iter_mut().find(|(n, _)| n == k) {
        Some(slot) => slot.1 = v,
        None => p.push((k.to_string(), v)),
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub enum ToApp {
    Frame(FrameIn),
    Quit,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct FrameIn {
    pub seq: u64,
    pub time: f64,
    pub views: Vec<ViewIn>,
    pub gone: Vec<ViewId>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ViewIn {
    pub id: ViewId,
    pub kind: String,
    /// Logical size. For an embedded view: the host's rectangle divided by its zoom.
    pub size: [f32; 2],
    /// Physical pixels per logical pixel: the monitor's scale times any zoom of the hosts.
    pub scale: f32,
    pub focused: bool,
    /// Whether input may reach the view. False: look but don't touch.
    pub live: bool,
    /// Set by whoever placed or embedded the view.
    pub params: Params,
    /// Values arriving through links.
    pub inputs: Params,
    /// Saved state, sent once when a view is created again.
    pub restore: Option<Vec<u8>>,
    /// For a host: which of its embeds have a picture.
    pub embeds_live: Vec<(String, bool)>,
    pub events: Vec<Event>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub enum FromApp {
    Hello { protocol: u32, name: String, kinds: Vec<String> },
    Frame(FrameOut),
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct FrameOut {
    pub seq: u64,
    pub textures: Vec<TextureUpdate>,
    pub views: Vec<ViewOut>,
    pub draw_micros: u32,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ViewOut {
    pub id: ViewId,
    pub meshes: Vec<Mesh>,
    pub embeds: Vec<Embed>,
    /// Output ports whose value changed.
    pub outputs: Params,
    /// Keys the view handles in its present state; the others go to the borrower.
    pub keys: Vec<String>,
    pub state: Option<Vec<u8>>,
    pub marks: Vec<(String, String)>,
    pub cursor: Cursor,
}

/// A view of another app, drawn inside this view's picture.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Embed {
    /// Chosen by the host, stable across frames ("box-2").
    pub key: String,
    /// The kind of view wanted, such as "notes.render"; the shell finds the app.
    pub kind: String,
    pub params: Params,
    /// Drawn just before the host's mesh with this index: its place in the z-order.
    pub slot: u32,
    /// Where, in the host's logical coordinates: x, y, width, height.
    pub rect: [f32; 4],
    pub clip: [f32; 4],
    /// The embedded view draws at rect / zoom, with scale host scale times zoom.
    pub zoom: f32,
    pub live: bool,
}
