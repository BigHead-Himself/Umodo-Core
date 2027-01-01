//! What a view is made of. An app describes it, and Umodo's core draws it with default metal.
//!
//! Everything here is a part of the contract: it can get more kinds and more fields, but none of them goes away or comes to
//! mean something else. A core that doesn't know a kind yet leaves it out, and a field that isn't said is as usual.

use crate::color::{Color, Font};
use crate::say::{Held, Load};
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// One thing of a view, with those inside of it.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Node {
    /// It stays the same as long as the thing does.
    #[serde(rename = "i")]
    pub id: u64,
    #[serde(rename = "w")]
    pub what: What,
    #[serde(rename = "in", skip_serializing_if = "usual")]
    pub inside: Vec<Node>,
    #[serde(skip_serializing_if = "usual")]
    pub tip: String,
    /// What the app wants to hear of it besides clicks and changes, out of [`asks`].
    #[serde(skip_serializing_if = "usual")]
    pub asks: u8,
    /// The mouse carries this from here if it is dragged.
    #[serde(skip_serializing_if = "usual")]
    pub load: Option<Load>,
    /// The kinds of loads that can be let go here.
    #[serde(skip_serializing_if = "usual")]
    pub takes: Vec<String>,
    /// How the pointer looks over it, as in CSS: "grab", "pointer", "ew-resize".
    #[serde(skip_serializing_if = "usual")]
    pub cursor: String,
}

/// What can be asked for with [`Node::asks`].
pub mod asks {
    /// Whether the mouse is over it.
    pub const HOVER: u8 = 1;
    /// Where the mouse is over it.
    pub const MOVES: u8 = 2;
    /// How much room there is.
    pub const ROOM: u8 = 4;
    /// Whether it has the keyboard.
    pub const FOCUS: u8 = 8;
}

/// What somebody did with a thing.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "did", rename_all = "lowercase")]
pub enum Did {
    /// The button is "left", "right" or "middle". `at` is measured from the thing's corner, and in pictures of the app's own from
    /// that of the picture.
    Clicked {
        button: String,
        twice: bool,
        held: Held,
        at: [f32; 2],
    },
    /// A control has another value.
    Set { to: Value },
    /// The keyboard came, or went.
    Focus { on: bool },
    /// Enter ended a field.
    Entered,
    /// A menu, a pop-up or a fold is open now, or closed.
    Opened { on: bool },
    /// A pop-up has ended: "done" or "left".
    Ended { how: String },
    /// "start", then "move" as often as the mouse goes on, and "end".
    Pulled { phase: String, at: [f32; 2], by: [f32; 2], held: Held },
    /// The mouse is over it, or isn't any more.
    Over { at: Option<[f32; 2]> },
    /// What the mouse carried was let go here.
    Dropped { load: Load, at: [f32; 2] },
    Key { key: String, held: Held },
    /// There is this much room.
    Room { wide: f32, high: f32 },
    #[serde(other)]
    Unknown,
}

fn usual<T: Default + PartialEq>(t: &T) -> bool {
    *t == T::default()
}

/// JSON has no endless numbers.
pub fn finite(v: f32) -> f32 {
    if v.is_nan() { 0.0 } else { v.clamp(-1e6, 1e6) }
}

macro_rules! kind {
    (s) => { String };
    (b) => { bool };
    (y) => { bool };
    (f) => { f32 };
    (n) => { usize };
    (($t:ty)) => { $t };
}

macro_rules! set {
    ($n:ident s) => {
        pub fn $n(mut self, v: impl Into<String>) -> Self {
            self.$n = v.into();
            self
        }
    };
    ($n:ident b) => {
        pub fn $n(mut self, v: bool) -> Self {
            self.$n = v;
            self
        }
    };
    ($n:ident y) => {
        pub fn $n(mut self) -> Self {
            self.$n = true;
            self
        }
    };
    ($n:ident f) => {
        pub fn $n(mut self, v: f32) -> Self {
            self.$n = finite(v);
            self
        }
    };
    ($n:ident n) => {
        pub fn $n(mut self, v: usize) -> Self {
            self.$n = v;
            self
        }
    };
    ($n:ident $t:tt) => {};
}

/// The kinds of things. Behind each field: `s` a text, `b` yes or no, `y` yes, `f` a number, `n` a whole one; else its type. All but
/// the last have a function of the same name that says them.
macro_rules! kinds {
    ($($(#[$m:meta])* $name:ident { $($(#[$fm:meta])* $f:ident $t:tt),* $(,)? })*) => {
        $(
            $(#[$m])*
            #[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
            #[serde(default)]
            pub struct $name { $($(#[$fm])* #[serde(skip_serializing_if = "usual")] pub $f: kind!($t),)* }
            impl $name { $(set!($f $t);)* }
            impl From<$name> for What { fn from(w: $name) -> What { What::$name(w) } }
        )*
        #[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
        #[serde(tag = "k")]
        pub enum What {
            $($name($name),)*
            /// Nothing, or something that only a newer core knows.
            #[default]
            #[serde(other)]
            Nothing,
        }
        impl What {
            /// What it is called.
            pub fn name(&self) -> &'static str {
                match self { $(What::$name(_) => stringify!($name),)* What::Nothing => "" }
            }
        }
    };
}

kinds! {
    // ----- where things are ------------------------------------------------------------------------------------
    /// Things in a "row", a row that "wrap"s, a "col"umn, or in the "center" of one. "ends" has two groups inside, one for each
    /// end of the row. "first" is the first row of a part, between the icons in the corners.
    Group { how s, gap (Option<[f32; 2]>), /// What is in it can't be used now.
        off b, fade f, indent f, wide f, high f, /// The keys that the view asks for.
        keys (Vec<String>) }
    /// What doesn't fit scrolls. `to`: this one of the things in it is brought into view.
    Scroll { across b, both b, to (Option<usize>) }
    Gap { size f }
    /// The room that is left at this place was taken to be this wide. The app is told if it isn't.
    Room { wide f, high f }
    /// A card whose inside can be folded away. Inside are two groups: what is at the right of its title, and its inside, as long as
    /// that is open.
    Nest { icon s, title s, info s, says s, about s, closed y, fixed y, mini y, drag y, dim b, tint (Option<f32>) }
    Seg { raised y, sunken y, hole y, moat y, beside y, pad (Option<f32>), tint (Option<f32>), icon s, title s }
    Divider {}
    /// Something that can be clicked or dragged as a whole.
    Region { on b }
    // ----- what pops up ----------------------------------------------------------------------------------------
    /// The menu of what it is inside of: for the left button, a "panel" for controls that stays open, "context" for the right
    /// button. Inside of another menu with an icon and a text, it is a "sub"menu.
    Menu { how s, icon s, text s }
    Row { how s, icon s, text s, hot s, on b }
    Pop { quick y, icon s, title s, at (Option<[f32; 2]>), top y, wide f, confirm (Option<String>), danger y, can (Option<bool>) }
    Ask { title s, text s, action s }
    // ----- texts -----------------------------------------------------------------------------------------------
    Text { text s, icon s, /// "" a text that wraps, "entry" one line, "md" with Markdown, "faint".
        how s, font (Font), color (Color) }
    Nothing_ { icon s, title s, text s }
    Chip { icon s, text s, hue (Option<f32>) }
    Keys { keys s }
    Progress { part f, wide f, text s, mark (Option<f32>) }
    Ring { part f, size f, icon s }
    Waits { size f }
    Spark { values (Vec<f64>), size ([f32; 2]), color (Color), bars y }
    Pie { values (Vec<(f64, Color)>), size f }
    // ----- controls --------------------------------------------------------------------------------------------
    Btn { text s, icon s, tip s, hot s, badge s, letters s, on b, flat y, main y, danger y, big y, small y, left y, arrow y, fill y, wide f, high f, most f,
        tint (Option<Color>), ink (Option<Color>), drag y }
    Field { text s, faint s, icon s, tip s, lines n, high f, wide f, font (Option<Font>), clear y, focus b, bare y, right b, secret y, wrong b,
        ink (Option<Color>), enter_ends y, tab_types y }
    Tags { all (Vec<String>), faint s, known (Vec<String>), hue (Option<f32>) }
    Drop { all (Vec<Choice>), now (Option<usize>), faint s, tip s, wide f, icon s, bare y }
    Choice { icon s, text s, tip s, stays y, line y }
    Num { value (f64), step (f64), min (Option<f64>), max (Option<f64>), unit s, tip s, name s, wide f, arrows y, endless y, typing b, mixed b, bare y,
        /// Only whole numbers.
        whole b }
    Slide { value (f64), high (Option<f64>), from (f64), to (f64), step (f64), log y, upright y, long f, colors (Vec<Color>), marks (Vec<f64>), tip s, name s, whole b }
    Dial { value (f64), from (f64), to (f64), step (f64), size f, tip s, whole b }
    /// A name with a control at its right and a way back to what is usual. Inside is the control.
    Setv { icon s, title s, tip s, mixed b, copy b, lock (Option<bool>), resets (Option<bool>), back s, share (Option<f32>) }
    Toggle { /// "check", "switch" or "radio". Without `on`, some are and some aren't.
        how s, on (Option<bool>), text s }
    /// One of several: "radios", "segments", "cycle" or "tabs".
    One { how s, all (Vec<Choice>), now (Option<usize>), wide f, counts (Vec<usize>) }
    Rate { stars n, of n }
    /// A time of a day, or a duration, in milliseconds.
    Time { ms (i64), duration y, seconds y, millis y, tip s }
    /// A day as "2027-01-31".
    Day { day s, today s, faint s, text s, tip s, wide f, marked (Vec<String>) }
    /// A month from which a day is chosen.
    Month { month s, day s, today s, marked (Vec<String>) }
    Hue { color (Color), full b, tip s }
    Icon { now s, title s, first (Vec<String>) }
    Hotkey { keys s, twice b, across b, faint s }
    // ----- the app's own drawing -------------------------------------------------------------------------------
    /// A picture of its own. A width of 0 is all there is. Places are measured from its corner.
    Canvas { size ([f32; 2]), shapes (Vec<Shape>), drags b, clicks b }
    // ----- from the core's services ----------------------------------------------------------------------------
    Lanes { lanes (Vec<Lane>), view ([f64; 2]), all ([f64; 2]), now (Option<f64>), chosen (Option<u64>), head (Option<f64>), left (Option<f32>), no_names y, edit b, down b,
        more (Value) }
    Graph { data (Value), size ([f32; 2]) }
    /// Rows with cells to type in.
    Cells { heads (Vec<Cell>), rows (Vec<Vec<String>>), more (Value) }
    /// A day, a week, a month or a year, and the way to the one before and after it. Inside is what else is in that row.
    Period { now (Value), scales (Vec<String>), today s, marked (Vec<String>) }
    /// What is understood of a line while it is typed.
    Quick { text s, example s, words (Vec<Word>), before (Vec<(String, String)>) }
    Goals { all (Value) }
    /// The Explorer with what the app has given it: one of its parts.
    Explore { kind s, part s }
}

/// A span of time in a lane.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Span {
    pub id: u64,
    pub from: f64,
    pub to: f64,
    #[serde(skip_serializing_if = "usual")]
    pub text: String,
    #[serde(skip_serializing_if = "usual")]
    pub icon: String,
    #[serde(skip_serializing_if = "usual")]
    pub color: Color,
    #[serde(skip_serializing_if = "usual")]
    pub dim: bool,
    #[serde(skip_serializing_if = "usual")]
    pub more: Value,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Lane {
    pub title: String,
    #[serde(skip_serializing_if = "usual")]
    pub icon: String,
    #[serde(skip_serializing_if = "usual")]
    pub spans: Vec<Span>,
    #[serde(skip_serializing_if = "usual")]
    pub fixed: bool,
    #[serde(skip_serializing_if = "usual")]
    pub high: f32,
    #[serde(skip_serializing_if = "usual")]
    pub more: Value,
}

/// A column of [`Cells`].
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Cell {
    pub title: String,
    pub wide: f32,
    #[serde(skip_serializing_if = "usual")]
    pub number: bool,
    #[serde(skip_serializing_if = "usual")]
    pub says: bool,
    #[serde(skip_serializing_if = "usual")]
    pub faint: String,
}

/// Something that was understood.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Word {
    pub icon: String,
    pub text: String,
}

/// A part of a picture of the app's own.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "k", rename_all = "lowercase")]
pub enum Shape {
    Rect { at: [f32; 4], #[serde(default, skip_serializing_if = "usual")] round: f32, #[serde(default, skip_serializing_if = "usual")] fill: Color, #[serde(default, skip_serializing_if = "usual")] line: Color, #[serde(default, skip_serializing_if = "usual")] thick: f32 },
    Line { points: Vec<[f32; 2]>, color: Color, thick: f32, #[serde(default, skip_serializing_if = "usual")] closed: bool, #[serde(default, skip_serializing_if = "usual")] fill: Color },
    Circle { at: [f32; 2], r: f32, #[serde(default, skip_serializing_if = "usual")] fill: Color, #[serde(default, skip_serializing_if = "usual")] line: Color, #[serde(default, skip_serializing_if = "usual")] thick: f32 },
    /// `to`: which corner or edge of the text is at the place: "left top", "center", "right". `room`: what is longer is cut.
    Text { at: [f32; 2], text: String, #[serde(default, skip_serializing_if = "usual")] to: String, #[serde(default, skip_serializing_if = "usual")] font: Font, #[serde(default, skip_serializing_if = "usual")] color: Color, #[serde(default, skip_serializing_if = "usual")] room: f32 },
    Icon { at: [f32; 2], icon: String, size: f32, #[serde(default, skip_serializing_if = "usual")] color: Color },
    /// A part of a ring or of a pie. Turns are counted from the top, 1 is all around.
    Slice { at: [f32; 2], inner: f32, outer: f32, from: f32, to: f32, color: Color },
    /// Whatever comes inside is cut to this part.
    Cut { at: [f32; 4], shapes: Vec<Shape> },
    /// A place that takes the mouse by itself. What is in `hover` is only seen while the mouse is over it.
    Zone { id: u64, at: [f32; 4], #[serde(default, skip_serializing_if = "usual")] tip: String, #[serde(default, skip_serializing_if = "usual")] cursor: String, #[serde(default, skip_serializing_if = "usual")] drags: bool, #[serde(default, skip_serializing_if = "usual")] hover: Vec<Shape>, #[serde(default, skip_serializing_if = "usual")] asks: u8 },
    /// Triangles: places, colors as "#rrggbbaa" and three numbers for each of them.
    Mesh { points: Vec<[f32; 2]>, colors: Vec<Color>, three: Vec<u32> },
    #[serde(other)]
    Unknown,
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_view_survives_the_way_and_says_only_what_is_unusual() {
        let b = Node { id: u64::MAX, what: Btn::default().text("Split").icon("scissors").on(true).into(), ..Default::default() };
        let all = Node { what: Group::default().how("row").into(), inside: vec![b], ..Default::default() };
        let j = serde_json::to_value(&all).unwrap();
        assert_eq!(j, json!({"i": 0, "w": {"k": "Group", "how": "row"}, "in": [{"i": u64::MAX, "w": {"k": "Btn", "text": "Split", "icon": "scissors", "on": true}}]}));
        assert_eq!(serde_json::from_str::<Node>(&j.to_string()).unwrap(), all);
    }

    #[test]
    fn what_a_newer_app_says_is_left_out() {
        let n: Node = serde_json::from_value(json!({"i": 1, "w": {"k": "Hologram", "deep": [1, 2]}, "new": true, "in": [{"i": 2, "w": {"k": "Text", "text": "here", "sparkles": 3}}]})).unwrap();
        assert_eq!(n.what, What::Nothing);
        assert_eq!(n.inside[0].what, Text::default().text("here").into());
        let s: Vec<Shape> = serde_json::from_value(json!([{"k": "blob", "x": 1}, {"k": "circle", "at": [1, 2], "r": 3, "fill": "accent*0.5"}])).unwrap();
        assert_eq!(s[0], Shape::Unknown);
        assert!(matches!(s[1], Shape::Circle { r: 3.0, .. }));
        assert_eq!(serde_json::from_value::<Did>(json!({"did": "sang", "song": 1})).unwrap(), Did::Unknown);
    }
}
