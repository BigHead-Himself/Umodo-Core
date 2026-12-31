//! Default metal: how panes and slots lie, and the controls in them. Menus, the panels of apps and plugins, doos and the
//! insides of boxes are all described with it. Windows ([`super::work::Areas`]) and pages ([`super::text::Boxes`]) use the
//! same words for their areas and boxes.
//!
//! It follows the tiling mechanic of Umodo's plan (Planning.md, "Tiling Mechanic"): a pane holds slots, in a row or in a
//! column, and never another pane.

use super::common::{Color, Empty, form, words};
use super::run::{Does, Hotkey};
use crate::schema::{Grade, Problem};
use schemars::{JsonSchema, Schema, SchemaGenerator};
use serde::de::{DeserializeOwned, Error};
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use serde_json::{Map, Value, json};
use std::borrow::Cow;
use std::marker::PhantomData;

/// The words that say how things lie.
pub const WAYS: [&str; 4] = ["row", "column", "beside", "stacked"];

/// Said of a pane that stands in a row or a column.
pub const ONLY_SLOTS: &str = "a row or a column only holds slots; panes lie in `beside` or `stacked`";

/// Said of apps, areas or boxes that stand in a row or a column.
pub const NO_ROWS: &str = "only slots lie in a row or a column; apps, areas and boxes lie in `beside` or `stacked`";

/// How the panes and slots of a menu, a box, a panel or a doo lie. A row and a column are panes, and hold slots. Beside and
/// stacked hold panes. Anything else is a slot, which has a pane to itself if it isn't in a row or a column.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(untagged)]
pub enum Tiles<S> {
    Row(Row<S>),
    Column(Column<S>),
    Beside(Beside<S>),
    Stacked(Stacked<S>),
    Slot(S),
}

impl<S: Default> Default for Tiles<S> {
    fn default() -> Self {
        Tiles::Slot(S::default())
    }
}

macro_rules! ways {
    ($($(#[$m:meta])* $name:ident $called:literal { $(#[$w:meta])* $field:ident : $of:ty, $($(#[$f:meta])* $more:ident : $ty:ty,)* })*) => {$(
        $(#[$m])*
        #[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
        #[serde(rename_all = "kebab-case", bound(deserialize = "S: DeserializeOwned"))]
        #[schemars(rename = $called)]
        pub struct $name<S> {
            $(#[$w])*
            pub $field: Vec<$of>,
            $(
                $(#[$f])*
                #[serde(default, skip_serializing_if = "Empty::empty")]
                pub $more: $ty,
            )*
            #[serde(flatten)]
            pub pane: Pane,
        }
    )*};
}

ways! {
    /// A pane whose slots are next to each other. They are as wide as each other, unless something else is said.
    Row "RowOf{S}" {
        /// Its slots, from left to right.
        #[serde(deserialize_with = "slots")]
        #[schemars(with = "Vec<OneSlot<S>>")]
        row: S,
        /// The share of the width that each gets, like [0.6, 0.4]. Only if the user set them.
        widths: Vec<f64>,
        /// "fit": each slot is as wide as what is in it.
        sizes: Option<Sizes>,
        /// What it does when there isn't enough room.
        narrow: Option<Narrow>,
    }
    /// A pane whose slots are on top of each other. Each is as high as what is in it, unless something else is said.
    Column "ColumnOf{S}" {
        /// Its slots, from top to bottom.
        #[serde(deserialize_with = "slots")]
        #[schemars(with = "Vec<OneSlot<S>>")]
        column: S,
        /// "even": all slots are as high as each other.
        sizes: Option<Sizes>,
        /// What it does when there isn't enough room.
        narrow: Option<Narrow>,
    }
    /// Panes next to each other.
    Beside "BesideOf{S}" {
        /// From left to right.
        beside: Tiles<S>,
        /// The share of the width that each gets, like [0.6, 0.4]. Only if the user set them.
        widths: Vec<f64>,
    }
    /// Panes on top of each other. Each is as high as what is in it.
    Stacked "StackedOf{S}" {
        /// From top to bottom.
        stacked: Tiles<S>,
    }
}

form! {
    /// What can be said about a pane, or about several that lie together.
    #[schemars(inline)]
    Pane {
        ;
        /// A name, so that other parts of the file can speak of it.
        id: Option<String>,
        /// A header above it.
        title: Option<String>,
        /// The icon in the header.
        icon: Option<String>,
        /// Whether it can be folded away, and how it is at first. Without it, it can't.
        fold: Option<Fold>,
        /// What is drawn below or around its slots, from the outside in.
        look: Vec<Look>,
        /// The look goes around each slot rather than around all of them.
        each: bool,
        /// A hue from 0 to 360 that tints it. The theme decides how strongly.
        #[schemars(range(min = 0, max = 360))]
        tint: Option<f64>,
    }
}

words! {
    Sizes {
        /// As large as what is in it.
        Fit,
        /// All as large as each other.
        Even,
    }
    Fold { Open, Closed }
    #[schemars(rename = "PaneLook")]
    Look {
        /// A box lighter than what it lies on.
        Raised,
        /// A box darker than what it lies on.
        Sunken,
        /// An edge with a shadow inwards.
        Hole,
        /// A thicker border around the slots.
        Moat,
        /// Thin lines between the slots, as in a table.
        Lines,
        None,
    }
    Narrow {
        /// Slots that don't fit go to the next line.
        Wrap,
        Scroll,
        /// Scrolls slot by slot, with an arrow at the edge.
        Steps,
    }
    Arrows { UpDown, LeftRight }
}

/// Whether this is panes or a pane, and not a slot.
pub fn is_pane(v: &Value) -> bool {
    v.is_object() && WAYS.iter().any(|w| v.get(w).is_some())
}

/// The slots of a pane.
fn slots<'de, D: Deserializer<'de>, S: DeserializeOwned>(d: D) -> Result<Vec<S>, D::Error> {
    only_slots(d, ONLY_SLOTS)
}

/// Slots, and `why` there can't be panes among them: one would be read as an empty slot.
pub(crate) fn only_slots<'de, D: Deserializer<'de>, S: DeserializeOwned>(d: D, why: &str) -> Result<Vec<S>, D::Error> {
    let l = Vec::<Value>::deserialize(d)?;
    l.into_iter().map(|v| if is_pane(&v) { Err(D::Error::custom(why)) } else { serde_json::from_value(v).map_err(D::Error::custom) }).collect()
}

/// The schema of `S`, but without these words, so that what has one of them isn't taken for a slot with a strange key.
pub(crate) fn without<S: JsonSchema>(g: &mut SchemaGenerator, words: &[&str], why: &str) -> Schema {
    let mut s = g.subschema_for::<S>();
    s.insert("properties".into(), words.iter().map(|w| (w.to_string(), json!({"not": {}, "description": why}))).collect::<Map<_, _>>().into());
    s
}

/// The schema of a slot in a row or a column.
pub struct OneSlot<S>(PhantomData<S>);

impl<S: JsonSchema> JsonSchema for OneSlot<S> {
    fn inline_schema() -> bool {
        true
    }
    fn schema_name() -> Cow<'static, str> {
        format!("SlotOf{}", S::schema_name()).into()
    }
    fn json_schema(g: &mut SchemaGenerator) -> Schema {
        without::<S>(g, &WAYS, ONLY_SLOTS)
    }
}

/// Reads and describes what is made of panes. Which of the forms it is stands in its keys, so what is wrong in it can be said
/// about that form. `$not`: the words that have no form here, and `$why`.
macro_rules! layout {
    ($name:ident $(<$s:ident>)? = $called:expr; $($word:literal $var:ident $form:ty,)* | $slot:ident $of:ty, $not:expr, $why:expr; $about:literal) => {
        impl<'de $(, $s: serde::de::DeserializeOwned)?> serde::Deserialize<'de> for $name $(<$s>)? {
            fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
                let v = serde_json::Value::deserialize(d)?;
                let e = |e: serde_json::Error| <D::Error as serde::de::Error>::custom(e);
                $(
                    if v.get($word).is_some() {
                        return serde_json::from_value(v).map($name::$var).map_err(e);
                    }
                )*
                let barred: &[&str] = $not;
                if barred.iter().any(|w| v.get(w).is_some()) {
                    return Err(<D::Error as serde::de::Error>::custom($why));
                }
                serde_json::from_value(v).map($name::$slot).map_err(e)
            }
        }
        impl $(<$s: schemars::JsonSchema>)? schemars::JsonSchema for $name $(<$s>)? {
            fn schema_name() -> std::borrow::Cow<'static, str> {
                $called.into()
            }
            fn json_schema(g: &mut schemars::SchemaGenerator) -> schemars::Schema {
                let forms = [$(g.subschema_for::<$form>(),)* crate::types::metal::without::<$of>(g, &crate::types::metal::WAYS, $why)];
                schemars::json_schema!({"description": $about, "anyOf": forms})
            }
        }
    };
}
pub(crate) use layout;

layout! {
    Tiles<S> = format!("TilesOf{}", S::schema_name());
    "row" Row Row<S>, "column" Column Column<S>, "beside" Beside Beside<S>, "stacked" Stacked Stacked<S>, |
    Slot S, &[], ONLY_SLOTS;
    "How panes and slots lie. {\"row\": […]} and {\"column\": […]} are panes, and only have slots in them. {\"beside\": […]} and {\"stacked\": […]} hold panes. Anything else is a slot, which has a pane to itself here."
}

/// What lies in one of the four words.
pub enum Inner<'a, L: Layout> {
    Panes(&'a [L]),
    Slots(&'a [L::Slot]),
}

/// One of the four words, what lies in it, and the shares that each gets, with the word for them.
pub struct Way<'a, L: Layout> {
    pub word: &'static str,
    pub inner: Inner<'a, L>,
    pub share: &'static str,
    pub shares: &'a [f64],
}

/// What is made of panes: a menu, a box, a page, a window.
pub trait Layout: Sized {
    type Slot;
    /// Err: it is a slot itself.
    fn way(&self) -> Result<Way<'_, Self>, &Self::Slot>;

    /// The slots in reading order, with where they stand.
    fn slots(&self) -> Vec<(String, &Self::Slot)> {
        fn go<'a, L: Layout>(l: &'a L, at: String, out: &mut Vec<(String, &'a L::Slot)>) {
            match l.way() {
                Err(s) => out.push((at, s)),
                Ok(Way { word, inner: Inner::Slots(s), .. }) => out.extend(s.iter().enumerate().map(|(i, x)| (format!("{at}/{word}/{i}"), x))),
                Ok(Way { word, inner: Inner::Panes(p), .. }) => p.iter().enumerate().for_each(|(i, x)| go(x, format!("{at}/{word}/{i}"), out)),
            }
        }
        let mut out = vec![];
        go(self, String::new(), &mut out);
        out
    }

    /// The rows and columns, with where they stand.
    fn rows(&self) -> Vec<(String, &[Self::Slot])> {
        fn go<'a, L: Layout>(l: &'a L, at: String, out: &mut Vec<(String, &'a [L::Slot])>) {
            match l.way() {
                Err(_) => {}
                Ok(Way { word, inner: Inner::Slots(s), .. }) => out.push((format!("{at}/{word}"), s)),
                Ok(Way { word, inner: Inner::Panes(p), .. }) => p.iter().enumerate().for_each(|(i, x)| go(x, format!("{at}/{word}/{i}"), out)),
            }
        }
        let mut out = vec![];
        go(self, String::new(), &mut out);
        out
    }

    /// There must be as many shares as things that get one, and together they make 1.
    fn check(&self, at: &str, out: &mut Vec<Problem>) {
        let Ok(Way { word, inner, share, shares }) = self.way() else { return };
        let (n, what) = match &inner {
            Inner::Panes(p) => (p.len(), "pane"),
            Inner::Slots(s) => (s.len(), "slot"),
        };
        check_shares(word, n, what, share, shares, at, out);
        if let Inner::Panes(p) = inner {
            p.iter().enumerate().for_each(|(i, x)| x.check(&format!("{at}/{word}/{i}"), out));
        }
    }
}

/// `word`: what has the shares, `n` and `what`: how many things get one. `share`: the key that they stand in.
pub(crate) fn check_shares(word: &str, n: usize, what: &str, share: &str, shares: &[f64], at: &str, out: &mut Vec<Problem>) {
    let sum = shares.iter().sum::<f64>();
    let say = if shares.is_empty() {
        return;
    } else if shares.len() != n {
        format!("{word} has {}, but {} {share}; they are taken as even", crate::schema::count(n, what), shares.len())
    } else if (sum - 1.0).abs() > 0.02 {
        format!("the {share} make {sum:.2} together instead of 1; they are scaled to fit")
    } else {
        return;
    };
    out.push(Problem { grade: Grade::Odd, at: format!("{at}/{share}"), say });
}

impl<S> Layout for Tiles<S> {
    type Slot = S;
    fn way(&self) -> Result<Way<'_, Self>, &S> {
        Ok(match self {
            Tiles::Row(x) => Way { word: "row", inner: Inner::Slots(&x.row), share: "widths", shares: &x.widths },
            Tiles::Column(x) => Way { word: "column", inner: Inner::Slots(&x.column), share: "", shares: &[] },
            Tiles::Beside(x) => Way { word: "beside", inner: Inner::Panes(&x.beside), share: "widths", shares: &x.widths },
            Tiles::Stacked(x) => Way { word: "stacked", inner: Inner::Panes(&x.stacked), share: "", shares: &[] },
            Tiles::Slot(s) => return Err(s),
        })
    }
}

impl<S> Tiles<S> {
    /// What is said about it as a whole.
    pub fn pane(&self) -> Option<&Pane> {
        Some(match self {
            Tiles::Row(x) => &x.pane,
            Tiles::Column(x) => &x.pane,
            Tiles::Beside(x) => &x.pane,
            Tiles::Stacked(x) => &x.pane,
            Tiles::Slot(_) => return None,
        })
    }
}

/// The word for panes that corresponds to one for slots.
const LIFTED: [(&str, &str); 2] = [("row", "beside"), ("column", "stacked")];

/// A first look for rows and columns that hold panes, or that say how apps, areas or boxes lie. Only the schema knows whether
/// it is meant that way.
pub fn odd_rows(v: &Value) -> bool {
    fn some(v: &Value) -> bool {
        LIFTED.iter().any(|(w, to)| v.get(w).is_some() || matches!(v.get(to), Some(Value::Array(l)) if l.iter().any(some)))
    }
    match v {
        Value::Object(m) => {
            LIFTED.iter().any(|(w, _)| matches!(m.get(*w), Some(Value::Array(l)) if l.iter().any(is_pane)))
                || ["apps", "areas", "boxes"].iter().any(|k| m.get(*k).is_some_and(some))
                || m.values().any(odd_rows)
        }
        Value::Array(l) => l.iter().any(odd_rows),
        _ => false,
    }
}

/// A row or a column that can't be one, because of what is in it: says `beside` or `stacked` instead. Returns that word.
pub fn reword(pane: &mut Value) -> Option<&'static str> {
    let m = pane.as_object_mut()?;
    let (word, to) = LIFTED.into_iter().find(|w| m.contains_key(w.0) && !m.contains_key(w.1))?;
    let place = m.keys().position(|k| k == word)?;
    let l = m.shift_remove(word)?;
    m.shift_insert(place, to.into(), l);
    Some(to)
}

/// Takes the panes out of a row or a column: they lie beside each other or on top of each other then, and so do the slots
/// before, between and after them, each group in a pane of its own. Nothing moves by that. Returns the word that says so
/// now. None: there is none in it.
pub fn lift(pane: &mut Value) -> Option<&'static str> {
    let m = pane.as_object_mut()?;
    let (word, to) = LIFTED.into_iter().find(|w| matches!(m.get(w.0), Some(Value::Array(l)) if l.iter().any(is_pane)) && !m.contains_key(w.1))?;
    let place = m.keys().position(|k| k == word)?;
    let Some(Value::Array(l)) = m.shift_remove(word) else { return None };
    let shares = if word == "row" { m.shift_remove("widths") } else { None };
    let shares: Vec<f64> = shares.iter().filter_map(Value::as_array).flatten().filter_map(Value::as_f64).collect();
    let share = |i: usize| if shares.len() == l.len() { shares[i] } else { 0.0 };
    // These are about slots.
    let own: Vec<(&str, Value)> = ["sizes", "narrow"].into_iter().filter_map(|k| Some((k, m.shift_remove(k)?))).collect();
    let (mut panes, mut widths, mut i) = (vec![], vec![], 0);
    while i < l.len() {
        let n = if is_pane(&l[i]) { 1 } else { l[i..].iter().take_while(|x| !is_pane(x)).count() };
        let sum: f64 = (i..i + n).map(share).sum();
        panes.push(if n == 1 {
            l[i].clone()
        } else {
            let mut one = Map::new();
            one.insert(word.into(), l[i..i + n].to_vec().into());
            if sum > 0.0 {
                one.insert("widths".into(), (i..i + n).map(|j| (share(j) / sum * 1e4).round() / 1e4).collect::<Vec<_>>().into());
            }
            one.extend(own.iter().map(|(k, v)| (k.to_string(), v.clone())));
            one.into()
        });
        widths.push((sum * 1e4).round() / 1e4);
        i += n;
    }
    m.shift_insert(place, to.into(), panes.into());
    if shares.len() == l.len() {
        m.shift_insert(place + 1, "widths".into(), widths.into());
    }
    Some(to)
}

/// What a slot of default metal holds: one control, a text, a picture. The first key says which, and its value is what
/// it shows or is set to. An empty object is an empty slot.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Part {
    pub what: Option<(Control, Value)>,
    pub more: More,
}

macro_rules! controls {
    ($($id:ident $word:literal $spec:literal $kind:literal $about:literal;)*) => {
        /// The controls and other parts of default metal.
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
        pub enum Control { $($id),* }
        impl Control {
            pub const ALL: &'static [Control] = &[$(Control::$id),*];
            /// The key in the file.
            pub fn word(self) -> &'static str { match self { $(Control::$id => $word),* } }
            /// Its name in the P-Spec.
            pub fn spec(self) -> &'static str { match self { $(Control::$id => $spec),* } }
            /// The type of its value, as JSON Schema names it.
            pub fn value(self) -> &'static str { match self { $(Control::$id => $kind),* } }
            pub fn about(self) -> &'static str { match self { $(Control::$id => $about),* } }
        }
    };
}

controls! {
    Button "button" "abtn" "string" "Runs what `does` says. Its value is the text on it.";
    Plus "plus" "pbtn" "string" "A button that adds something, or shows the remaining options.";
    MenuButton "menu-button" "mbtn" "string" "A button that opens the menu in `menu`.";
    AskAi "ask-ai" "aibtn" "string" "A button that opens a field to ask an AI for something. `about` tells the AI what it is for.";
    Delete "delete" "xbtn" "string" "A button with an X that removes something.";
    Checkbox "checkbox" "cbox" "boolean" "A box with a mark in it when it is on.";
    Switch "switch" "swi" "boolean" "A switch.";
    Toggle "toggle" "tbtn" "boolean" "A button that stays down. `choices` can hold its text when off and when on.";
    Padlock "padlock" "padbtn" "boolean" "A padlock: true is locked.";
    Eye "eye" "eyebtn" "boolean" "An eye: true is visible.";
    Dropdown "dropdown" "dropd" "any" "A list that opens to choose from `choices`.";
    Radio "radio" "radio" "any" "All `choices` are in sight, with a circle before each.";
    Buttons "buttons" "hbtn" "any" "All `choices` are in sight, as buttons of which one is lit.";
    Cycle "cycle" "cbtn" "any" "A button that goes to the next of `choices` with each click.";
    Calendar "calendar" "dropc" "string" "A date, chosen from a calendar.";
    Slider "slider" "floslid" "number" "A slider from `min` to `max`. With `step` it goes in steps.";
    Dial "dial" "dial" "number" "A knob from `min` to `max`.";
    Number "number" "flobox" "number" "A field for a number. With `step` 1 it takes whole numbers only.";
    Field "field" "txtbox" "string" "A field for text. `lines` makes it higher than one line.";
    ColorPicker "color" "clsee" "string" "A color, chosen in a color picker.";
    ColorBox "color-box" "clbox" "string" "The color square itself, without a button to open it.";
    HotkeyPicker "hotkey-field" "hotk" "string" "A hotkey, chosen by pressing it.";
    Label "label" "ent" "string" "Only text, an icon, or both.";
    Picture "picture" "pic" "string" "A picture file.";
    Video "video" "vid" "string" "A video file.";
    Progress "progress" "prog" "number" "A bar from 0 to 1, or a circle with `round`.";
    Sound "sound" "audi" "string" "The loudness of a sound that is playing or being recorded.";
    Graph "graph" "tinyg" "array" "A tiny graph of numbers, drawn as `as` says: line, bars, pie, heat.";
    Tabs "tabs" "dtbar" "object" "Tabs: each key is the title of a tab, its value what lies in it.";
    List "list" "bat" "any" "Many alike: a list of values, or the name of what gives them. `as` says how they lie: row, column, grid, table, cards, tiles, bricks, kanban, tree.";
    Divider "divider" "ddiv" "boolean" "A thin line between slots. true if the user can drag it.";
    Gap "gap" "emp" "any" "Empty space: \"stretch\" takes all that is left, a number is so many characters wide.";
    Holds "holds" "" "string" "The control for something that the file declares elsewhere, by its name: an input or an output of a doo, an info.";
    Doo "doo" "" "string" "The controls of a doo, by its name or path. `shows` says which of them, `with` sets the others.";
    Auto "auto" "" "string" "In a menu: what the automenu of this name finds grows here.";
    Category "category" "" "string" "In a menu: the name of a group of items, which takes a slot of its own.";
}

impl Control {
    pub fn read(word: &str) -> Option<Control> {
        Control::ALL.iter().copied().find(|c| c.word() == word)
    }
}

form! {
    /// What can be said about a part besides what it is.
    #[schemars(inline)]
    More {
        ;
        /// The name by which its value is known to the doo or plugin behind it, and to wires.
        name: Option<String>,
        /// The text beside it.
        title: Option<String>,
        /// The icon beside it, or on it.
        icon: Option<String>,
        /// The tooltip.
        tip: Option<String>,
        /// What an AI should know about it.
        about: Option<String>,
        /// The smallest value.
        min: Option<f64>,
        /// The largest value. For an automenu, the most slots that it may take.
        max: Option<f64>,
        /// The value goes in steps of this size.
        step: Option<f64>,
        /// Shown behind the number: "px", "%".
        unit: Option<String>,
        /// What there is to choose from: texts, or {"choice": "png", "title": "PNG"}. "-" is a line between them.
        choices: Vec<Choice>,
        /// Shown faintly while there is no value.
        faint: Option<String>,
        /// How many lines high a field is. For an automenu, how many rows, steps, rays or rings of it are in sight at once;
        /// more are scrolled.
        lines: Option<u32>,
        /// How it is shown. A graph: "bars" or "pie". A button: "tile", with a large icon above its text. A category: "middle",
        /// with its name in the middle.
        r#as: Option<String>,
        /// Little arrows beside it, to go up and down.
        arrows: Option<Arrows>,
        /// A larger, round button with only an icon.
        big: bool,
        /// Drawn around a circle instead of along a line.
        round: bool,
        /// In a radial menu, if it is the outermost of its band: the whole screen in its direction is its target.
        far: bool,
        /// Its color, where it has one of its own.
        tint: Option<Color>,
        /// What runs when it is clicked, or when its value changes.
        does: Option<Does>,
        /// More hotkeys that hold while the mouse is over it, like {"hotkey": "Ctrl+LMouse", "does": "umodo:select"}. Those
        /// of a category hold over each of the items that come after it.
        keys: Vec<Hotkey>,
        /// The menu that it opens: a file, or what lies in it.
        menu: Option<Box<Menulet>>,
        /// Where its value comes from: another part ("zoom"), an info ("rating"), or a formula ("=width / 2").
        from: Option<String>,
        /// It is only there while this formula is true.
        only_if: Option<String>,
        /// Which of a doo's inputs and outputs are shown, or which categories of an automenu, in this order.
        shows: Vec<String>,
        /// Values for the inputs of a doo that aren't shown.
        with: Map<String, Value>,
        /// What lies in it, for a button that is a region of its own.
        inside: Option<Box<Tiles<Part>>>,
        /// The category it belongs to, shown as a badge.
        badge: Option<String>,
        /// For an automenu: where the next slots go, "right", "left", "up" or "down". Without it, where there is room. In a
        /// radial menu, whatever it says, it fills all of its group: step below step, ray beside ray, ring after ring. Without
        /// it, it stays in its band there.
        grows: Option<Side>,
        /// For an automenu: its first slot says what the others are, by the name of their category or of the automenu.
        category_first: bool,
        /// Its name on the screen can be frozen while the rest scrolls.
        frozen: bool,
        /// How high its slot is, in points, if the user made it higher than what is in it.
        height: Option<f64>,
    }
}

words! { Side { Right, Left, Up, Down } }

/// A menu that opens from a button: a .umenu file, or its layout.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(untagged)]
pub enum Menulet {
    File(String),
    Layout(Tiles<Part>),
}

/// One of several things to choose from.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(untagged)]
pub enum Choice {
    Text(String),
    Number(f64),
    More {
        /// The value.
        choice: Value,
        /// What people see.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        title: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        icon: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        tip: Option<String>,
    },
}

impl Part {
    pub fn new(c: Control, v: impl Into<Value>) -> Part {
        Part { what: Some((c, v.into())), more: More::default() }
    }
    pub fn is(&self, c: Control) -> Option<&Value> {
        self.what.as_ref().filter(|w| w.0 == c).map(|w| &w.1)
    }
    pub fn text(&self, c: Control) -> Option<&str> {
        self.is(c).and_then(Value::as_str)
    }
}

impl Serialize for Part {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        let mut m = Map::new();
        if let Some((c, v)) = &self.what {
            m.insert(c.word().into(), v.clone());
        }
        if let Ok(Value::Object(more)) = serde_json::to_value(&self.more) {
            m.extend(more);
        }
        m.serialize(s)
    }
}

impl<'de> Deserialize<'de> for Part {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let mut m = Map::<String, Value>::deserialize(d)?;
        let word = m.keys().find(|k| Control::read(k).is_some()).cloned();
        let what = word.map(|w| (Control::read(&w).unwrap(), m.shift_remove(&w).unwrap()));
        let more = serde_json::from_value(Value::Object(m)).map_err(D::Error::custom)?;
        Ok(Part { what, more })
    }
}

impl JsonSchema for Part {
    fn schema_name() -> Cow<'static, str> {
        "Part".into()
    }
    fn json_schema(g: &mut SchemaGenerator) -> Schema {
        let mut s = More::json_schema(g);
        let mut props = Map::new();
        for c in Control::ALL {
            let mut one = Map::new();
            if c.value() != "any" {
                one.insert("type".into(), c.value().into());
            }
            one.insert("description".into(), c.about().into());
            props.insert(c.word().into(), Value::Object(one));
        }
        if let Some(Value::Object(p)) = s.get("properties").cloned() {
            props.extend(p);
        }
        s.insert("description".into(), "What a slot holds: one control, a text, a picture. The first key says which, and its value is what it shows or is set to: {\"slider\": 0.5, \"name\": \"zoom\", \"min\": 0, \"max\": 1}. {} is an empty slot.".into());
        s.insert("properties".into(), Value::Object(props));
        s
    }
}

/// What can be wrong in a layout of default metal.
pub fn check_metal(t: &Tiles<Part>, at: &str, out: &mut Vec<Problem>) {
    t.check(at, out);
    for (here, p) in t.slots() {
        check_part(p, &format!("{at}{here}"), out);
    }
}

/// What can be wrong in a slot of default metal.
pub fn check_part(p: &Part, here: &str, out: &mut Vec<Problem>) {
    let mut say = |grade, key: &str, say: String| out.push(Problem { grade, at: if key.is_empty() { here.into() } else { format!("{here}/{key}") }, say });
    let m = &p.more;
    if let Some((c, v)) = &p.what {
        let choice = matches!(c, Control::Dropdown | Control::Radio | Control::Buttons | Control::Cycle);
        if choice && m.choices.is_empty() && m.from.is_none() {
            say(Grade::Odd, "", format!("a {} needs `choices` to choose from", c.word()));
        }
        if choice
            && !v.is_null()
            && !m.choices.is_empty()
            && !m.choices.iter().any(|x| match x {
                Choice::Text(t) => v.as_str() == Some(t),
                Choice::Number(n) => v.as_f64() == Some(*n),
                Choice::More { choice, .. } => choice == v,
            })
        {
            say(Grade::Odd, c.word(), format!("{v} isn't one of the choices"));
        }
        if let (Some(n), true) = (v.as_f64(), matches!(c, Control::Slider | Control::Dial | Control::Number))
            && (m.min.is_some_and(|x| n < x) || m.max.is_some_and(|x| n > x))
        {
            say(Grade::Odd, c.word(), format!("{n} lies outside of `min` and `max`"));
        }
        if matches!(c, Control::Slider | Control::Dial) && (m.min.is_none() || m.max.is_none()) {
            say(Grade::Odd, "", format!("a {} needs `min` and `max`; 0 and 1 are taken", c.word()));
        }
    } else if (More { height: None, ..m.clone() }) != More::default() && m.title.is_none() && m.icon.is_none() {
        say(Grade::Wrong, "", "no key says what this is, like \"button\" or \"slider\"".into());
    }
    if let Some(f) = m.from.as_deref().and_then(|f| f.strip_prefix('=')).or(m.only_if.as_deref())
        && let Err(e) = crate::formula::parse(f)
    {
        say(Grade::Wrong, if m.only_if.is_some() { "only-if" } else { "from" }, format!("the formula can't be read: {}", e.say));
    }
    if let Some(i) = &m.inside {
        check_metal(i, &format!("{here}/inside"), out);
    }
    if let Some(Menulet::Layout(i)) = m.menu.as_deref() {
        check_metal(i, &format!("{here}/menu"), out);
    }
    for (i, k) in p.more.keys.iter().enumerate() {
        super::run::check_hotkey(k, &format!("{here}/keys/{i}"), out);
    }
}
