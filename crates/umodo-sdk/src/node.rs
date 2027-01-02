//! What a view is made of. An app describes it, and Umodo's core draws it with default metal.
//!
//! Everything here is a part of the contract: it can get more kinds and more fields, but none of them goes away or comes to
//! mean something else. A core that doesn't know a kind yet leaves it out, and a field that isn't said is as usual.

use crate::color::{Color, Font};
use crate::say::{Held, Input, Load};
use jiff::civil::Date;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashMap;
use std::sync::Arc;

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

impl Node {
    /// It says more than that it is there, so that it is worth not to say it twice.
    fn large(&self) -> bool {
        use What::*;
        self.id != 0 && (!self.inside.is_empty() || matches!(self.what, Lanes(_) | Weeks(_) | Graph(_) | Heat(_) | Cells(_) | Canvas(_) | Film(_) | Reader(_) | Object(_)))
    }

    fn all_large<'a>(&'a self, all: &mut HashMap<u64, &'a Node>) {
        if self.large() {
            all.entry(self.id).or_insert(self);
        }
        self.inside.iter().for_each(|n| n.all_large(all));
    }

    /// What is to be said of a view if `old` was the last that was said of it: of what is as it was, only that.
    pub fn news(&self, old: &Node) -> Node {
        fn one(n: &Node, had: &HashMap<u64, &Node>) -> Node {
            if n.large() && had.get(&n.id).is_some_and(|o| *o == n) {
                return Node { id: n.id, what: Same {}.into(), ..Default::default() };
            }
            let inside = n.inside.iter().map(|n| one(n, had)).collect();
            Node { id: n.id, what: n.what.clone(), inside, tip: n.tip.clone(), asks: n.asks, load: n.load.clone(), takes: n.takes.clone(), cursor: n.cursor.clone() }
        }
        let mut had = HashMap::new();
        old.all_large(&mut had);
        one(self, &had)
    }

    /// The whole view again, out of its [`news`](Node::news) and the one before.
    pub fn whole(mut self, old: &Node) -> Node {
        fn one(n: &mut Node, had: &HashMap<u64, &Node>) {
            if let What::Same(_) = n.what {
                if let Some(o) = had.get(&n.id) {
                    *n = (*o).clone();
                }
                return;
            }
            n.inside.iter_mut().for_each(|n| one(n, had));
        }
        let mut had = HashMap::new();
        old.all_large(&mut had);
        one(&mut self, &had);
        self
    }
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
    /// That it is clicked, for what usually only says something.
    pub const CLICK: u8 = 16;
    /// That it is dragged.
    pub const DRAG: u8 = 32;
    /// For the whole view: whether somebody types in one of its fields.
    pub const WRITES: u8 = 64;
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
    /// A control has another value. `more`: the mouse still holds it. Once it is let go, the last value comes again without that.
    Set {
        to: Value,
        #[serde(default, skip_serializing_if = "usual")]
        more: bool,
    },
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
    /// Somebody types in a field of the view from now on, or doesn't any more.
    Writes { on: bool },
    /// There is this much room.
    Room { wide: f32, high: f32 },
    /// What was done on a board since the last time, in its order.
    Input {
        #[serde(deserialize_with = "crate::say::known")]
        all: Vec<Input>,
    },
    #[serde(other)]
    Unknown,
}

impl Did {
    pub fn set(to: Value) -> Did {
        Did::Set { to, more: false }
    }
}

/// A text that is the same one as long as it isn't another: that is seen without reading it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Words(pub Arc<str>);

impl From<String> for Words {
    fn from(s: String) -> Self {
        Words(s.into())
    }
}
impl Serialize for Words {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&self.0)
    }
}
impl<'de> Deserialize<'de> for Words {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        String::deserialize(d).map(Words::from)
    }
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
    /// As it was the last time that this view was said, with everything in it.
    Same {}
    // ----- where things are ------------------------------------------------------------------------------------
    /// Things in a "row", a row that "wrap"s, a "col"umn, or in the "center" of one. "ends" has two groups inside, one for each
    /// end of the row. "first" is the first row of a part, between the icons in the corners.
    Group { how s, gap (Option<[f32; 2]>), /// What is in it can't be used now.
        off b, fade f, indent f, wide f, high f, /// The keys that the view asks for, before anything else gets them.
        keys (Vec<String>), /// Those that it gets as long as nobody types in a field.
        typed (Vec<String>), /// What plays: everything inside that follows it goes on by itself.
        play (Option<Playing>) }
    /// What doesn't fit scrolls. `to`: this one of the things in it is brought into view.
    Scroll { across b, both b, to (Option<usize>) }
    Gap { size f }
    /// The room that is left at this place was taken to be this wide. The app is told if it isn't.
    Room { wide f, high f }
    /// A card whose inside can be folded away. Inside are two groups: what is at the right of its title, and its inside, as long as
    /// that is open.
    Nest { icon s, title s, info s, says s, about s, closed y, fixed y, mini y, drag y, dim b, tint (Option<f32>) }
    /// A ground that holds things together. `lit`: the one of several that the rest of the view is about.
    Seg { raised y, sunken y, hole y, moat y, beside y, lit b, pad (Option<f32>), tint (Option<f32>), icon s, title s }
    Divider {}
    /// The results of an area that shows some, or one of the sections around them: whatever belongs in the part that it is in.
    Explore {}
    /// Something that can be clicked or dragged as a whole.
    Region { on b }
    /// Columns beside each other, each on a ground of its own. Inside is a group for each. They share the width; where each would get
    /// narrower than `least`, the row scrolls sideways. `lit`: those that stand out. What is let go over one of them comes as its
    /// number and the load.
    Columns { least f, lit (Vec<usize>) }
    /// A list without an end, whose things have the numbers from `from` to `to` and may have any height; until it was seen, each is
    /// taken to be as high as `guess`. Inside are groups for those in `has`. The app is told which are in sight. `go`: it goes to one
    /// of them, once for each number: to its end, or to its beginning.
    Reel { from (i64), to (i64), has (Vec<i64>), guess f, go (Option<(u64, i64, bool)>) }
    /// Columns beside each other that share the room, as large as `shares` says at first. The edges between them can be dragged. Inside
    /// is a group for each.
    Split { least f, shares (Vec<f32>) }
    // ----- what pops up ----------------------------------------------------------------------------------------
    /// The menu of what it is inside of: for the left button, a "panel" for controls that stays open, "context" for the right
    /// button. Inside of another menu with an icon and a text, it is a "sub"menu.
    Menu { how s, icon s, text s }
    Row { how s, icon s, text s, hot s, on b }
    Pop { quick y, icon s, title s, at (Option<[f32; 2]>), /// Beside something in lanes or weeks: the id of these, and that of the thing.
        by (Option<(u64, u64)>), top y, wide f, confirm (Option<String>), danger y, can (Option<bool>) }
    Ask { title s, text s, action s }
    // ----- texts -----------------------------------------------------------------------------------------------
    Text { text s, icon s, /// "" a text that wraps, "entry" one line, "md" with Markdown, "faint".
        how s, font (Font), color (Color) }
    Nothing_ { icon s, title s, text s }
    /// A line of a list, which can be clicked as a whole: a point, a time or the like in a column of its own, an icon, a name, what
    /// is said about it, and something at its end. `part`: how much there is of it. Below it, `more` in as many lines as it takes, and
    /// `foot` in one, with what stands at its end. Inside is what else is at its right.
    Line { text s, icon s, lead s, says s, right s, more s, foot s, dot (Option<Color>), ink (Option<Color>), part (Option<f32>), on b, dim b, card y, drag y, high f, wide f }
    /// A point in a color, with or without a word.
    Point { text s, color (Color) }
    Chip { icon s, text s, hue (Option<f32>) }
    Keys { keys s }
    Progress { part f, wide f, text s, mark (Option<f32>) }
    Ring { part f, size f, icon s }
    /// A time that goes on by itself, from when it is said on: how many milliseconds have passed, or are left if it runs `down`. Below
    /// 0, it has been over for so long. With a `size`, there is a ring around it that is full after `of` milliseconds. `text` stands in
    /// place of the time, `says` below it, and `over` there once it is over. `soon`: another color for the last of it.
    Clock { ms (i64), down y, still b, of (i64), size f, text s, says s, over s, color (Option<Color>), soon (Option<(i64, Color)>), font (Option<Font>) }
    Waits { size f }
    Spark { values (Vec<f64>), size ([f32; 2]), color (Color), bars y }
    Pie { values (Vec<(f64, Color)>), size f }
    // ----- controls --------------------------------------------------------------------------------------------
    Btn { text s, icon s, tip s, hot s, badge s, letters s, on (Option<bool>), flat y, main y, danger y, big y, small y, left y, arrow y, fill y, wide f, high f, most f,
        tint (Option<Color>), ink (Option<Color>), drag y }
    Field { text s, faint s, icon s, tip s, lines n, high f, wide f, font (Option<Font>), clear y, focus b, /// It gets the keyboard when it comes up.
        first y, bare y, right b, secret y, wrong b,
        ink (Option<Color>), enter_ends y, tab_types y }
    Tags { all (Vec<String>), faint s, known (Vec<String>), hue (Option<f32>) }
    Drop { all (Vec<Choice>), now (Option<usize>), faint s, tip s, wide f, icon s, bare y }
    Choice { icon s, text s, tip s, stays y, line y }
    Num { value (f64), step (f64), min (Option<f64>), max (Option<f64>), unit s, tip s, name s, wide f, arrows y, endless y, typing b, mixed b, bare y,
        /// Only whole numbers.
        whole b }
    Slide { value (f64), high (Option<f64>), from (f64), to (f64), step (f64), log y, upright y, long f, colors (Vec<Color>), marks (Vec<f64>), tip s, name s, whole b,
        /// It goes over these, and the one that it is on is said at its right.
        names (Vec<String>) }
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
    /// A month from which a day is chosen. `wide`: it is as wide as there is room, and can have more: how full its days are, from 0
    /// to 1, and a stretch of several days, which can be dragged over.
    Month { month s, day s, today s, marked (Vec<String>), wide b, full (Vec<(String, f32)>), to s, drags y, tip s }
    Hue { color (Color), full b, tip s }
    Icon { now s, title s, first (Vec<String>) }
    /// A picture or a film that stands for something, as wide as there is room if `wide` isn't said, and never higher than `high`. `file` is
    /// whole, or from the user's folder on. A click chooses another one, which is kept with the app, and its file is what this is set to: "" if it has none
    /// any more. `icon` and `text` stand there as long as there is none. `still`: it is only looked at, and a film goes on by itself;
    /// elsewhere one moves while the mouse is over it.
    Pic { file s, icon s, text s, wide f, high f, films y, still y }
    Hotkey { keys s, twice b, across b, faint s }
    // ----- the app's own drawing -------------------------------------------------------------------------------
    /// A picture of its own. A width of 0 is all there is. Places are measured from its corner.
    Canvas { size ([f32; 2]), shapes (Vec<Shape>), drags b, clicks b }
    /// A place whose input goes to the app as it comes, in all the room there is: where the mouse goes, its buttons, the wheel, and while
    /// the part is used, the keys that it wants. What is inside lies above each other, each in the same room, and only shows something.
    Board { /// With spaces between them: "Escape A Shift+A Ctrl+C". "*" is all of them. Hotkeys get the others.
        keys s, /// What is typed comes as a text too.
        text b, /// It hears where the mouse goes beyond its edge too.
        grabs b, /// The wheel, and drags with the right button, are for what is around it: the canvas that it lies on.
        lets b }
    /// A drawdoo, drawn as everywhere, in all the room there is. Inside are its objects, the lowest first. Its place `middle` is in the
    /// middle of the room, and all of it is `zoom` times as large.
    Drawing { middle ([f64; 2]), zoom (f64), /// Only in this part of the room: left, top, right, bottom.
        at (Option<[f32; 4]>), /// How its lines look: "", "glitch" or "scribbles".
        look s, /// Where its pictures are.
        folder s, ground (Color), /// Dots on the ground, as far from each other as can be seen well.
        dots (Color) }
    /// An object of a drawing, as a file with a drawdoo says it.
    Object { is (Words), /// What the chance in its look goes by.
        seed (u64), /// The curve itself, for one that is only being drawn: places, and how wide it is there.
        line (Vec<[f32; 3]>) }
    // ----- what plays ------------------------------------------------------------------------------------------
    /// The strip under what plays: to play it, the moment, how fast and how loud. Inside is what else is at its end, in so much room.
    Strip { ready b, loud (f64), marks (Vec<f64>), more f }
    /// A film made of pictures, in all the room there is: each is seen from its moment on. `points`: where a pointer is from a moment on,
    /// as a part of the width and the height. `says`: what is written below it, from when to when. `icon` and `text` stand there as
    /// long as there is no picture.
    Film { pictures (Vec<(f64, String)>), points (Vec<(f64, f32, f32)>), says (Vec<(f64, f64, String)>), icon s, text s }
    /// A file that is heard from the moment `from` on, as long as this is in sight. What is leapt over isn't in it.
    Sound { file s, from (f64), loud (f64) }
    /// A text with Markdown, with its pictures, whose files are in `folder`. Its `links` can be clicked. One that has a moment lights up
    /// when what plays comes there, and stays so for `stays` seconds.
    Reader { text s, folder s, links (Vec<Link>), stays (f64) }
    // ----- from the core's services ----------------------------------------------------------------------------
    /// Spans of time in lanes, along a ruler.
    Lanes { lanes (Vec<Lane>), view ([f64; 2]), all ([f64; 2]), now (Option<f64>), head (Option<f64>), chosen (Option<u64>), range (Option<(usize, f64, f64)>), left (Option<f32>),
        /// Spans can be moved, in steps of this many microseconds.
        edit (Option<f64>), near b, down b, share b, within b, hours b, played b, no_names b, long f, least f,
        /// Lanes get a little higher where there is room for it.
        fills b,
        /// Its head is where what plays is, and the view goes on with it.
        plays b,
        /// Above lanes that go downwards: what takes whole ones.
        tops (Option<Vec<Top>>),
        /// What a click on the name of a lane does.
        name_tip s,
        /// How much time something takes that the mouse carries here, if the lanes take it.
        carried (f64) }
    /// A month as weeks below each other that go on without an end. `stays` has what goes on from four weeks before the month to
    /// ten weeks after its beginning, in the order of its time. Where there is little room, what is on `day` is listed below.
    Weeks { month (Date), today (Date), stays (Vec<Stay>), chosen (Option<u64>), day (Option<Date>), numbers b }
    Graph { series (Vec<Series>), /// "line", "steps", "area", "stack", "bars" or "pile".
        form s, names (Vec<String>), time b, unit s, titles ([String; 2]), goals (Vec<(f64, String)>), no_legend b, high f, floating b, log b, flip b, smooth b, values b, shares b, picks b, chosen (Vec<f64>) }
    /// A field for each pair of a column and a row, the stronger its value the fuller. `says`: the title and the text of its tooltip.
    Heat { columns (Vec<String>), rows (Vec<String>), values (Vec<Vec<Option<f64>>>), says (Vec<Vec<(String, String)>>), color (Color), cell f }
    /// Rows with cells to type in. `fits`: what fits the text that is being typed in a column. `go`: the caret goes to a row and a
    /// column, once for each number.
    Cells { heads (Vec<Cell>), rows (Vec<Vec<String>>), total (Option<Vec<String>>), fits (Option<(usize, String, Vec<(String, String, String)>)>), go (Option<(u64, usize, usize)>), finds b }
    /// Blocks below each other whose order counts. Inside is a group for each of them, or nothing if it is folded away.
    Stack { what s, all (Vec<Block>), paste b }
    /// A day, a week, a month or a year, and the way to the one before and after it. Inside is what else is in that row.
    Period { now (Value), scales (Vec<String>), today s, marked (Vec<String>) }
    /// What is understood of a line while it is typed, and what was added before.
    Quick { text s, example s, words (Vec<crate::kit::Word>), before (Vec<(String, String)>), focus b }
    Goals { all (Vec<crate::kit::Goal>) }
}

/// How something plays, such as a sound or a film, when this is said. From then on, it goes on by itself.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Playing {
    /// Where it is and how long it is, in seconds.
    pub at: f64,
    pub long: f64,
    #[serde(skip_serializing_if = "usual")]
    pub on: bool,
    /// 1: as fast as it was recorded.
    pub speed: f64,
    /// It begins again when it is over.
    #[serde(skip_serializing_if = "usual")]
    pub again: bool,
    /// Stretches that it leaps over: from, to.
    #[serde(skip_serializing_if = "usual")]
    pub skips: Vec<(f64, f64)>,
}

impl Default for Playing {
    fn default() -> Playing {
        Playing { at: 0.0, long: 0.0, on: false, speed: 1.0, again: false, skips: vec![] }
    }
}

impl Playing {
    /// Where it is so many seconds later.
    pub fn after(&self, seconds: f64) -> f64 {
        if !self.on {
            return self.at;
        }
        let (mut at, mut left) = (self.at, seconds.max(0.0) * self.speed.max(0.0));
        // However short it is, and however long it plays over and over: this is enough.
        for _ in 0..10_000 {
            let next = self.skips.iter().filter(|p| p.1 > at && p.1 > p.0 && p.0 < self.long).min_by(|a, b| a.0.total_cmp(&b.0));
            let end = next.map_or(self.long, |p| p.0.max(at));
            if at + left < end {
                return at + left;
            }
            left -= end - at;
            at = next.map_or(self.long, |p| p.1.min(self.long));
            if at >= self.long {
                if !self.again || self.long <= 0.0 {
                    return self.long;
                }
                at = 0.0;
            }
        }
        at
    }

    /// Whether it still goes on so many seconds later.
    pub fn goes(&self, seconds: f64) -> bool {
        self.on && self.long > 0.0 && (self.again || self.after(seconds) < self.long)
    }

    /// How much of a stretch it leaps over.
    pub fn skipped(&self, from: f64, to: f64) -> f64 {
        self.skips.iter().map(|p| (p.1.min(to) - p.0.max(from)).max(0.0)).sum()
    }
}

/// What somebody did on the strip of what plays.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub enum Played {
    Play(bool),
    /// To this moment, in seconds.
    Go(f64),
    Speed(f64),
    Again(bool),
    /// From 0 to 1.
    Loud(f64),
}

/// A part of a line that can be clicked, in [`Reader`].
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Link {
    pub line: usize,
    /// Bytes of what the line says without its marks. A picture is a link as a whole.
    pub from: usize,
    pub to: usize,
    /// The moment that it belongs to, in seconds.
    #[serde(skip_serializing_if = "usual")]
    pub at: Option<f64>,
    #[serde(skip_serializing_if = "usual")]
    pub tip: String,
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
    /// What its tooltip says besides its name and its time.
    #[serde(skip_serializing_if = "usual")]
    pub about: String,
    /// Not sure, or only planned.
    #[serde(skip_serializing_if = "usual")]
    pub faint: bool,
    /// Below its name, where there is room.
    #[serde(skip_serializing_if = "usual")]
    pub more: String,
    /// It can't be moved.
    #[serde(skip_serializing_if = "usual")]
    pub fixed: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Lane {
    pub title: String,
    #[serde(skip_serializing_if = "usual")]
    pub icon: String,
    #[serde(skip_serializing_if = "usual")]
    pub color: Option<Color>,
    #[serde(skip_serializing_if = "usual")]
    pub spans: Vec<Span>,
    /// Values over time, drawn behind the spans, from 0 to 1.
    #[serde(skip_serializing_if = "usual")]
    pub curve: Vec<(f64, f32)>,
    #[serde(skip_serializing_if = "usual")]
    pub high: f32,
    /// What the time in sight is counted from: with a lane for each day, its midnight.
    #[serde(skip_serializing_if = "usual")]
    pub start: f64,
    /// Behind everything.
    #[serde(skip_serializing_if = "usual")]
    pub back: Vec<(f64, f64, Color)>,
    /// It stands out: the selected one, or today.
    #[serde(skip_serializing_if = "usual")]
    pub lit: bool,
    /// Nothing in it can be changed. Dragging marks a stretch of time.
    #[serde(skip_serializing_if = "usual")]
    pub fixed: bool,
    /// Along its far edge, and narrow: what really was, beside what was planned.
    #[serde(skip_serializing_if = "usual")]
    pub side: Vec<Span>,
}

/// What takes whole lanes, above them: where each lane is a day, something that goes on for days.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Top {
    pub id: u64,
    /// Its first and its last lane. They may lie beside those that are there.
    pub from: i64,
    pub to: i64,
    pub text: String,
    #[serde(skip_serializing_if = "usual")]
    pub icon: String,
    #[serde(skip_serializing_if = "usual")]
    pub color: Color,
    /// What its tooltip says besides its name.
    #[serde(skip_serializing_if = "usual")]
    pub about: String,
    /// Not sure, or only planned.
    #[serde(skip_serializing_if = "usual")]
    pub faint: bool,
    /// It can't be moved.
    #[serde(skip_serializing_if = "usual")]
    pub fixed: bool,
}

/// What takes a day or several, or has a time in one, in [`Weeks`].
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Stay {
    pub id: u64,
    pub from: Date,
    pub to: Date,
    /// The time it begins at, as it is said. Empty: it takes whole days.
    #[serde(skip_serializing_if = "usual")]
    pub at: String,
    pub text: String,
    #[serde(skip_serializing_if = "usual")]
    pub icon: String,
    #[serde(skip_serializing_if = "usual")]
    pub color: Color,
    /// What its tooltip says besides its name.
    #[serde(skip_serializing_if = "usual")]
    pub about: String,
    /// Not sure, or only planned.
    #[serde(skip_serializing_if = "usual")]
    pub faint: bool,
    /// It can't be moved.
    #[serde(skip_serializing_if = "usual")]
    pub fixed: bool,
}

/// What was done in weeks.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub enum WeekDid {
    Clicked(u64),
    Double(u64),
    Menu(u64),
    /// A day was clicked beside everything that is on it.
    Day(Date),
    DayDouble(Date),
    DayMenu(Date),
    /// The number of a day was clicked.
    Open(Date),
    /// It was carried to a day that is so many days later.
    Moved { id: u64, by: i64 },
    /// Dragged out over empty days.
    New { from: Date, to: Date },
}

/// What is under the mouse in weeks.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub enum WeekOver {
    #[default]
    Nothing,
    Day(Date),
    Number(Date),
    Stay(u64),
}

/// What was done in lanes.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub enum LaneDid {
    Clicked { lane: usize, id: u64 },
    Double { lane: usize, id: u64 },
    Menu { lane: usize, id: u64 },
    /// An empty place was clicked, at this moment.
    Empty { lane: usize, at: f64 },
    EmptyDouble { lane: usize, at: f64 },
    EmptyMenu { lane: usize, at: f64 },
    /// Dragged out in an empty place.
    New { lane: usize, from: f64, to: f64 },
    /// Marked in a lane where nothing can be changed.
    Range { lane: usize, from: f64, to: f64 },
    /// A span was moved, or one of its ends. `lane`: where it is now, `was`: where it was.
    Changed { lane: usize, was: usize, id: u64, from: f64, to: f64 },
    /// The ruler was clicked.
    Ruler(f64),
    /// The name of a lane was clicked.
    Head(usize),
    HeadMenu(usize),
    /// A lane was dragged to the place of another.
    Order { from: usize, to: usize },
    /// What takes whole lanes was carried to those so much further on.
    Top { id: u64, by: i64 },
    /// An empty place above a lane was clicked, where whatever takes whole lanes is.
    Above { lane: usize },
    AboveDouble { lane: usize },
    AboveMenu { lane: usize },
}

/// What is under the mouse in lanes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub enum LaneOver {
    #[default]
    Nothing,
    Ruler,
    Head(usize),
    Lane(usize),
    Moment(usize, u64),
    Span(usize, u64),
    End(usize, u64),
    /// What takes whole lanes, and an empty place beside it.
    Top(u64),
    Above(usize),
}

impl LaneOver {
    pub fn name(self) -> &'static str {
        match self {
            LaneOver::Nothing => "nothing",
            LaneOver::Ruler => "ruler",
            LaneOver::Head(_) | LaneOver::Lane(_) => "lane",
            LaneOver::Moment(..) => "moment",
            LaneOver::Span(..) => "span",
            LaneOver::End(..) => "end",
            LaneOver::Top(_) => "top",
            LaneOver::Above(_) => "above",
        }
    }
}

/// Values of a graph that belong together.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Series {
    pub name: String,
    pub color: Color,
    pub points: Vec<[f64; 2]>,
    /// Without a line between them.
    #[serde(skip_serializing_if = "usual")]
    pub dots: bool,
}

/// A column of [`Cells`].
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Cell {
    pub title: String,
    /// Its share of the room, or its width if it is more than 20.
    pub wide: f32,
    /// Can be typed in. The others only say something.
    pub typed: bool,
    #[serde(skip_serializing_if = "usual")]
    pub right: bool,
    #[serde(skip_serializing_if = "usual")]
    pub faint: String,
}

/// What a block of a stack says, whether it is open or not.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Block {
    pub icon: String,
    pub title: String,
    /// At its end.
    #[serde(skip_serializing_if = "usual")]
    pub right: String,
    #[serde(skip_serializing_if = "usual")]
    pub hue: Option<f32>,
    /// It counts.
    pub on: bool,
}

/// A part of a picture of the app's own.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "k", rename_all = "lowercase")]
pub enum Shape {
    Rect { at: [f32; 4], #[serde(default, skip_serializing_if = "usual")] round: f32, #[serde(default, skip_serializing_if = "usual")] fill: Color, #[serde(default, skip_serializing_if = "usual")] line: Color, #[serde(default, skip_serializing_if = "usual")] thick: f32 },
    /// `dash`: how long its dashes are, and how far they are from each other.
    Line { points: Vec<[f32; 2]>, color: Color, thick: f32, #[serde(default, skip_serializing_if = "usual")] closed: bool, #[serde(default, skip_serializing_if = "usual")] fill: Color, #[serde(default, skip_serializing_if = "usual")] dash: [f32; 2] },
    Circle { at: [f32; 2], r: f32, #[serde(default, skip_serializing_if = "usual")] fill: Color, #[serde(default, skip_serializing_if = "usual")] line: Color, #[serde(default, skip_serializing_if = "usual")] thick: f32 },
    /// `to`: which corner or edge of the text is at the place: "left top", "center", "right". `room`: what is longer is cut.
    Text { at: [f32; 2], text: String, #[serde(default, skip_serializing_if = "usual")] to: String, #[serde(default, skip_serializing_if = "usual")] font: Font, #[serde(default, skip_serializing_if = "usual")] color: Color, #[serde(default, skip_serializing_if = "usual")] room: f32 },
    /// A text in a box that is as large as it needs. `to` is a corner or an edge of the box. Lines that get wider than `room` go on below.
    Note { at: [f32; 2], text: String, #[serde(default, skip_serializing_if = "usual")] to: String, #[serde(default, skip_serializing_if = "usual")] font: Font, #[serde(default, skip_serializing_if = "usual")] color: Color, #[serde(default, skip_serializing_if = "usual")] room: f32, #[serde(default, skip_serializing_if = "usual")] fill: Color, #[serde(default, skip_serializing_if = "usual")] line: Color, #[serde(default, skip_serializing_if = "usual")] round: f32, #[serde(default, skip_serializing_if = "usual")] pad: [f32; 2] },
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
        let b = Node { id: u64::MAX, what: Btn { text: "Split".into(), icon: "scissors".into(), on: Some(true), ..Default::default() }.into(), ..Default::default() };
        let all = Node { what: Group::default().how("row").into(), inside: vec![b], ..Default::default() };
        let j = serde_json::to_value(&all).unwrap();
        assert_eq!(j, json!({"i": 0, "w": {"k": "Group", "how": "row"}, "in": [{"i": u64::MAX, "w": {"k": "Btn", "text": "Split", "icon": "scissors", "on": true}}]}));
        assert_eq!(serde_json::from_str::<Node>(&j.to_string()).unwrap(), all);
    }

    #[test]
    fn what_plays_goes_on_by_itself() {
        let mut p = Playing { at: 1.0, long: 10.0, on: true, speed: 2.0, skips: vec![(4.0, 6.0), (9.0, 10.0)], ..Default::default() };
        assert_eq!((p.after(0.0), p.after(1.0), p.after(1.5), p.after(2.0)), (1.0, 3.0, 6.0, 7.0));
        // The last stretch is leapt over, so it is over when it gets there.
        assert_eq!((p.after(3.0), p.goes(2.9), p.goes(3.0)), (10.0, true, false));
        assert_eq!((p.skipped(0.0, 5.0), p.skipped(5.0, 10.0)), (1.0, 2.0));
        p.again = true;
        assert_eq!((p.after(3.5), p.goes(1000.0)), (1.0, true));
        p.on = false;
        assert_eq!((p.after(3.0), p.goes(0.0)), (1.0, false));
    }

    #[test]
    fn what_is_as_it_was_is_only_said_once() {
        let words = |id: u64, s: &str| Node { id, what: Text::default().text(s).into(), ..Default::default() };
        let held = |id: u64, inside: Vec<Node>| Node { id, what: Group::default().into(), inside, ..Default::default() };
        let old = held(1, vec![held(2, vec![words(3, "a"), words(4, "b")]), held(5, vec![words(6, "c")])]);
        let new = held(1, vec![held(5, vec![words(6, "c")]), held(2, vec![words(3, "a"), words(4, "B")]), held(7, vec![])]);
        let news = new.news(&old);
        assert_eq!((&news.inside[0].what, news.inside[0].inside.len()), (&Same {}.into(), 0));
        assert_eq!(news.inside[1].inside[1], words(4, "B"));
        assert_eq!(news.whole(&old), new);
        // All of it at once.
        assert_eq!(old.news(&old).what, Same {}.into());
        assert_eq!(old.news(&old).whole(&old), old);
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
