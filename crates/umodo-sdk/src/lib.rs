//! An Umodo app: it says what it is ([`Manifest`]), and draws the parts that the shell asks for ([`App`]). It runs on a
//! thread of its own ([`start`]) or in a process of its own ([`serve`] and [`spawn`]); the shell can't tell the difference.
//!
//! An app never sees a window. It gets the rectangles that its inner areas and panel sections have in one, with the input
//! that is meant for them, and gives back triangles. So a slow or broken app can't stop the others, and everything around
//! the areas looks and works the same in all of them.

pub mod ai;
pub mod app;
pub mod host;
pub mod link;
pub mod manifest;
pub mod say;

pub use app::{App, Args, Cx, NoServices, Run, Services, Teller, View, Waker};
pub use host::{Host, embed};
pub use link::{LINK, Link, serve, spawn, start};
pub use manifest::*;
pub use say::*;

/// JSON inside of messages that don't have a form for it.
pub mod json_text {
    use serde::{Deserialize, Deserializer, Serializer};
    use serde_json::Value;

    pub fn serialize<S: Serializer>(v: &Value, s: S) -> Result<S::Ok, S::Error> {
        if s.is_human_readable() { serde::Serialize::serialize(v, s) } else { s.serialize_str(&v.to_string()) }
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Value, D::Error> {
        if d.is_human_readable() {
            return Value::deserialize(d);
        }
        serde_json::from_str(&String::deserialize(d)?).map_err(serde::de::Error::custom)
    }
}
