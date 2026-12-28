//! What all files share.

use schemars::{JsonSchema, Schema, SchemaGenerator, json_schema};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use serde_json::{Map, Value};
use std::borrow::Cow;

/// Nothing to say, so nothing is written.
pub trait Empty {
    fn empty(&self) -> bool;
}
impl<T> Empty for Option<T> {
    fn empty(&self) -> bool {
        self.is_none()
    }
}
impl<T> Empty for Vec<T> {
    fn empty(&self) -> bool {
        self.is_empty()
    }
}
impl Empty for Map<String, Value> {
    fn empty(&self) -> bool {
        self.is_empty()
    }
}
impl<T> Empty for std::collections::BTreeMap<String, T> {
    fn empty(&self) -> bool {
        self.is_empty()
    }
}
impl Empty for bool {
    fn empty(&self) -> bool {
        !*self
    }
}
impl Empty for String {
    fn empty(&self) -> bool {
        self.is_empty()
    }
}

/// Types for files: what stands before the `;` must be there, what comes after it may be left out, and is then left out
/// when written too. The comments end up in the JSON Schemas, where people and AIs read them.
macro_rules! form {
    ($(
        $(#[$m:meta])*
        $name:ident {
            $( $(#[$f:meta])* $field:ident : $ty:ty, )*
            $( ; $( $(#[$g:meta])* $more:ident : $mty:ty, )* )?
        }
    )*) => {$(
        #[derive(Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
        #[serde(rename_all = "kebab-case")]
        $(#[$m])*
        pub struct $name {
            $( $(#[$f])* pub $field: $ty, )*
            $( $( $(#[$g])* #[serde(default, skip_serializing_if = "crate::types::common::Empty::empty")] pub $more: $mty, )* )?
        }
        impl crate::types::common::Empty for $name {
            fn empty(&self) -> bool {
                *self == Self::default()
            }
        }
    )*};
}
pub(crate) use form;

/// A choice of words. The first one is what is meant if none is written.
macro_rules! words {
    ($(
        $(#[$m:meta])*
        $name:ident { $(#[$f:meta])* $first:ident $(, $(#[$g:meta])* $v:ident)* $(,)? }
    )*) => {$(
        #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
        #[serde(rename_all = "kebab-case")]
        $(#[$m])*
        pub enum $name { $(#[$f])* #[default] $first $(, $(#[$g])* $v)* }
        impl $name {
            pub const ALL: &'static [$name] = &[$name::$first $(, $name::$v)*];
        }
    )*};
}
pub(crate) use words;

form! {
    /// What every file starts with.
    #[schemars(inline)]
    Head {
        /// The type of the file and the version of its meaning, like "menu/1". Always the first key.
        umodo: String,
        ;
        /// The name that people see. Without it, the file's own name.
        title: Option<String>,
        /// A sentence or two for whoever reads the file, person or AI: what it is for, what to watch out for.
        about: Option<String>,
        /// What a program must know of to change this file without breaking it. One that doesn't know all of it only
        /// shows the file.
        needs: Vec<String>,
        /// An emoji, the name of one of Umodo's icons ("star"), or a picture file.
        icon: Option<String>,
        /// Tags, without the #. "work/2026" is also found as "work".
        tags: Vec<String>,
        /// Infos of the file, written as in a jinfo.
        infos: Infos,
        /// Who made it and what others may do with it, for files that are passed on.
        share: Option<Share>,
    }

    /// For files that are passed on.
    Share {
        ;
        /// Who made it.
        by: Option<String>,
        /// The version of the content, like "1.4.0" (not of the format).
        version: Option<String>,
        /// The license, by its short SPDX name, like "MIT" or "CC-BY-4.0".
        license: Option<String>,
        /// Where it comes from, and where newer versions are.
        web: Option<String>,
        /// What it was made from.
        from: Option<String>,
    }
}

impl Head {
    pub fn new(kind: &str, version: u32) -> Head {
        Head { umodo: format!("{kind}/{version}"), ..Default::default() }
    }
}

/// Keys and values that describe something. A list holds several values of the same key.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Infos(pub Map<String, Value>);

impl Infos {
    /// Puts a value in the place of what the key had, for programs that say something: `infos.put("rating", 5)`.
    pub fn put(&mut self, key: &str, value: impl Into<Value>) {
        self.0.insert(key.into(), value.into());
    }
}

impl Empty for Infos {
    fn empty(&self) -> bool {
        self.0.is_empty()
    }
}

impl JsonSchema for Infos {
    fn schema_name() -> Cow<'static, str> {
        "Infos".into()
    }
    fn json_schema(_: &mut SchemaGenerator) -> Schema {
        json_schema!({
            "type": "object",
            "description": "Infos: a key, and one value or a list of them. A value is a text, a number, true or false, a time (\"2026-07-15\"), a color (\"#ff8800\"), or an object whose first key says what it is: {\"file\": \"../Album/a.png\"}, {\"item\": \"0193…\"}, {\"amount\": 1250, \"unit\": \"EUR\"}, {\"from\": \"2026-07-15\", \"to\": \"2026-07-20\"}, {\"duration\": \"1h30m\"}. {\"value\": 4, \"by\": \"me\", \"infos\": {…}} says more about a value.",
            "additionalProperties": true,
            "examples": [{"rating": 4, "city": ["Rome", "Florence"], "date": "2026-07-15", "thumbnail": {"file": "../Album/pic23.png"}}]
        })
    }
}

/// One thing of a list: read, or kept as it is because this version of Umodo can't read it.
#[derive(Clone, Debug, PartialEq)]
pub enum Thing<T> {
    Good(T),
    Strange(Value, String),
}

/// A list in which one thing that can't be read doesn't take the others with it.
#[derive(Clone, Debug, PartialEq)]
pub struct Things<T>(pub Vec<Thing<T>>);

impl<T> Default for Things<T> {
    fn default() -> Self {
        Things(vec![])
    }
}

impl<T> From<Vec<T>> for Things<T> {
    fn from(v: Vec<T>) -> Self {
        Things(v.into_iter().map(Thing::Good).collect())
    }
}

impl<T> Empty for Things<T> {
    fn empty(&self) -> bool {
        self.0.is_empty()
    }
}

impl<T> Things<T> {
    pub fn good(&self) -> impl DoubleEndedIterator<Item = &T> {
        self.0.iter().filter_map(|t| if let Thing::Good(t) = t { Some(t) } else { None })
    }
    pub fn good_mut(&mut self) -> impl DoubleEndedIterator<Item = &mut T> {
        self.0.iter_mut().filter_map(|t| if let Thing::Good(t) = t { Some(t) } else { None })
    }
    /// With their places in the list, for messages.
    pub fn each(&self) -> impl Iterator<Item = (usize, &T)> {
        self.0.iter().enumerate().filter_map(|(i, t)| if let Thing::Good(t) = t { Some((i, t)) } else { None })
    }
    pub fn strange(&self) -> impl Iterator<Item = (usize, &str)> {
        self.0.iter().enumerate().filter_map(|(i, t)| if let Thing::Strange(_, why) = t { Some((i, why.as_str())) } else { None })
    }
    pub fn push(&mut self, t: T) {
        self.0.push(Thing::Good(t));
    }
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
    pub fn len(&self) -> usize {
        self.0.len()
    }
}

impl<T: Serialize> Serialize for Things<T> {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.collect_seq(self.0.iter().map(|t| match t {
            Thing::Good(t) => One::Good(t),
            Thing::Strange(v, _) => One::Strange(v),
        }))
    }
}

#[derive(Serialize)]
#[serde(untagged)]
enum One<'a, T> {
    Good(&'a T),
    Strange(&'a Value),
}

impl<'de, T: DeserializeOwned> Deserialize<'de> for Things<T> {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let all = Vec::<Value>::deserialize(d)?;
        Ok(Things(all.into_iter().map(thing).collect()))
    }
}

pub fn thing<T: DeserializeOwned>(v: Value) -> Thing<T> {
    match T::deserialize(&v) {
        Ok(t) => Thing::Good(t),
        Err(e) => Thing::Strange(v, e.to_string()),
    }
}

impl<T: JsonSchema> JsonSchema for Things<T> {
    fn schema_name() -> Cow<'static, str> {
        Vec::<T>::schema_name()
    }
    fn json_schema(g: &mut SchemaGenerator) -> Schema {
        Vec::<T>::json_schema(g)
    }
    fn inline_schema() -> bool {
        true
    }
}

/// A file, a folder, a page on the web or an item: its address, or an object with the address and what helps to find
/// it again when it has been moved. Paths are written with /, from the folder of the file that says them.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(untagged)]
pub enum Link {
    At(String),
    More(Box<Target>),
}

impl Default for Link {
    fn default() -> Self {
        Link::At(String::new())
    }
}

impl Link {
    /// The address to try first.
    pub fn address(&self) -> Option<&str> {
        match self {
            Link::At(s) => Some(s),
            Link::More(t) => t.address(),
        }
    }
}

impl From<&str> for Link {
    fn from(s: &str) -> Link {
        Link::At(s.into())
    }
}

form! {
    /// What a link points to, and every way to find it again. They are tried from the cheapest to the dearest: the path,
    /// the paths on this device, the number that the disk gave the file, a file of the same name and size, the same
    /// content. Whoever finds it writes down where, so that the next time takes one try.
    Target {
        ;
        /// The path of the file, from the folder of the file that says it.
        file: Option<String>,
        /// The path of the folder, if it is a folder.
        folder: Option<String>,
        /// Its item in Umodex.
        item: Option<String>,
        /// Which part of it is meant: "page=3", "title=Costs" (a title in the text), "t=10,20" (seconds),
        /// "xywh=percent:10,10,50,50", "sheet=Costs", "box=c7k2".
        part: Option<String>,
        /// The name to show.
        title: Option<String>,
        /// Where it was last found on each device: the device's name and the whole path.
        paths: Map<String, Value>,
        /// The id of the space that the path starts from, for files that are passed from one space to another.
        space_id: Option<String>,
        /// The numbers that disks gave it: the file system, the number of the disk, the number of the file, as in
        /// "ntfs:60ce708e9c336bbd:5000000012ab4". Linux gives the number of a deleted file to the next one: behind a dot
        /// follows which file it is that has this number, as in "ext4:0e1b3a77c2d4f689:24409e.6d7c39a0".
        ids: Vec<String>,
        /// Bytes.
        size: Option<u64>,
        /// When it was last changed.
        changed: Option<String>,
        /// When it was made. Together with its number, it stays the same wherever the file goes on a disk, and however it is
        /// changed.
        created: Option<String>,
        /// A fast fingerprint, "qf1:3f9a…": BLAKE3 of the size and of the beginning, the middle and the end.
        quick: Option<String>,
        /// The fingerprint of the whole content, like "blake3:af13…".
        hash: Option<String>,
        /// Names that it had before.
        names: Vec<String>,
        /// Where it is on the web, or where it came from.
        web: Vec<String>,
        /// When it was last found.
        seen: Option<String>,
    }
}

impl Target {
    pub fn address(&self) -> Option<&str> {
        self.file.as_deref().or(self.folder.as_deref()).or(self.web.first().map(String::as_str))
    }
}

/// A color: #rrggbb, #rrggbbaa for a see-through one, or the name of a color of the theme, like "accent".
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(transparent)]
pub struct Color(#[schemars(regex(pattern = r"^(#([0-9a-fA-F]{6}|[0-9a-fA-F]{8})|[a-z][a-z0-9-]*)$"), example = "#ff8800")] pub String);

/// How long: "250ms", "1.5s", "1h30m", "4d".
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(transparent)]
pub struct Duration(#[schemars(regex(pattern = r"^([0-9.]+ ?(us|ms|s|m|min|h|d|w|mo|y) ?)+$"), example = "250ms")] pub String);

impl Duration {
    pub fn micros(&self) -> Option<i64> {
        crate::time::read_duration(&self.0).map(|d| d.0)
    }
}

/// One text, or a list of them.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(untagged)]
pub enum OneOrMany {
    One(String),
    Many(Vec<String>),
}

impl OneOrMany {
    pub fn all(&self) -> &[String] {
        match self {
            OneOrMany::One(s) => std::slice::from_ref(s),
            OneOrMany::Many(v) => v,
        }
    }
}
