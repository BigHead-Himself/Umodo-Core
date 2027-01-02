//! What an Umodo app is made with. It says what it is ([`Manifest`]), what it can do, and what it shows, and Umodo's core
//! draws it and does everything else.

pub mod ai;
pub mod busy;
pub mod color;
pub mod cx;
pub mod explore;
pub mod kit;
pub mod manifest;
pub mod meanwhile;
pub mod node;
pub mod parts;
pub mod run;
pub mod say;
pub mod ui;

pub use emath;

pub use cx::{Args, Cx, NoServices, Run, Services, Teller, Waker};
pub use manifest::*;
pub use meanwhile::{Limit, Meanwhile, While};
pub use say::*;

/// What has fields that can be left out, inside of messages that have no form for that.
pub mod as_text {
    use serde::de::DeserializeOwned;
    use serde::{Deserialize, Deserializer, Serialize, Serializer};

    pub fn serialize<T: Serialize, S: Serializer>(v: &T, s: S) -> Result<S::Ok, S::Error> {
        if s.is_human_readable() { v.serialize(s) } else { s.serialize_str(&serde_json::to_string(v).map_err(serde::ser::Error::custom)?) }
    }

    pub fn deserialize<'de, T: DeserializeOwned, D: Deserializer<'de>>(d: D) -> Result<T, D::Error> {
        if d.is_human_readable() {
            return T::deserialize(d);
        }
        serde_json::from_str(&String::deserialize(d)?).map_err(serde::de::Error::custom)
    }
}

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
