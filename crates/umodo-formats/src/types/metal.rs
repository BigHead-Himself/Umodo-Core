//! Default metal: how rows, columns and panes lie, and the controls in them. Menus, the panels of apps and plugins, the
//! insides of boxes and the areas of windows are all described with it.

use super::common::{Color, Empty, form, words};
use super::run::{Does, Hotkey};
use crate::schema::{Grade, Problem};
use schemars::{JsonSchema, Schema, SchemaGenerator, json_schema};
use serde::de::{DeserializeOwned, Error};
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use serde_json::{Map, Value};
use std::borrow::Cow;

/// How things lie. Four words say it: row and column for the slots of one pane, beside and stacked for panes next to
/// each other and on top of each other. Anything else is a slot.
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
    ($($(#[$m:meta])* $name:ident $field:ident $(#[$i:meta])* $shares:ident $(($sizes:literal))?;)*) => {$(
        $(#[$m])*
        #[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
        #[serde(rename_all = "kebab-case", bound(deserialize = "S: DeserializeOwned"))]
        pub struct $name<S> {
            $(#[$i])*
            pub $field: Vec<Tiles<S>>,
            /// The share of the whole that each gets, like [0.6, 0.4]. Only if the user set them.
            #[serde(default, skip_serializing_if = "Empty::empty")]
            pub $shares: Vec<f64>,
            #[serde(flatten)]
            pub pane: Pane,
        }
    )*};
}

ways! {
    /// Slots of one pane, next to each other. They are as wide as each other, unless something else is said.
    Row row
        /// From left to right.
        widths;
    /// Slots of one pane, on top of each other. Each is as high as what is in it, unless something else is said.
    Column column
        /// From top to bottom.
        heights;
    /// Panes next to each other.
    Beside beside
        /// From left to right.
        widths;
    /// Panes on top of each other.
    Stacked stacked
        /// From top to bottom.
        heights;
}

form! {
    /// What can be said about a pane as a whole.
    #[schemars(inline)]
    Pane {
        ;
        /// "fit": each slot as large as what is in it. "even": all as large as each other.
        sizes: Option<Sizes>,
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
        /// What it does when there isn't enough room.
        narrow: Option<Narrow>,
        /// How wide it is, in points. For the towers of a menu and the panes of a box.
        width: Option<f64>,
        /// For the areas of a window: the app that all of them belong to.
        app: Option<String>,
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

impl<'de, S: DeserializeOwned> Deserialize<'de> for Tiles<S> {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        // Which of the forms it is stands in its keys, so what is wrong in it can be said about that form.
        let v = Value::deserialize(d)?;
        let has = |k: &str| v.get(k).is_some();
        let e = D::Error::custom;
        Ok(if has("row") {
            Tiles::Row(serde_json::from_value(v).map_err(e)?)
        } else if has("column") {
            Tiles::Column(serde_json::from_value(v).map_err(e)?)
        } else if has("beside") {
            Tiles::Beside(serde_json::from_value(v).map_err(e)?)
        } else if has("stacked") {
            Tiles::Stacked(serde_json::from_value(v).map_err(e)?)
        } else {
            Tiles::Slot(serde_json::from_value(v).map_err(e)?)
        })
    }
}

impl<S: JsonSchema> JsonSchema for Tiles<S> {
    fn schema_name() -> Cow<'static, str> {
        format!("TilesOf{}", S::schema_name()).into()
    }
    fn json_schema(g: &mut SchemaGenerator) -> Schema {
        // A slot is what has none of the four words, so that a fault inside a row isn't taken for a slot with a strange key.
        let mut slot = g.subschema_for::<S>();
        slot.insert("properties".into(), serde_json::json!({"row": false, "column": false, "beside": false, "stacked": false}));
        let forms = [g.subschema_for::<Row<S>>(), g.subschema_for::<Column<S>>(), g.subschema_for::<Beside<S>>(), g.subschema_for::<Stacked<S>>(), slot];
        json_schema!({
            "description": "How things lie: {\"row\": […]} and {\"column\": […]} for the slots of one pane, {\"beside\": […]} and {\"stacked\": […]} for panes. Anything else is a slot.",
            "anyOf": forms
        })
    }
}

impl<S> Tiles<S> {
    /// The word, what lies in it, the shares and the word for them.
    fn way(&self) -> Option<(&'static str, &Vec<Tiles<S>>, &'static str, &Vec<f64>, &Pane)> {
        Some(match self {
            Tiles::Row(x) => ("row", &x.row, "widths", &x.widths, &x.pane),
            Tiles::Column(x) => ("column", &x.column, "heights", &x.heights, &x.pane),
            Tiles::Beside(x) => ("beside", &x.beside, "widths", &x.widths, &x.pane),
            Tiles::Stacked(x) => ("stacked", &x.stacked, "heights", &x.heights, &x.pane),
            Tiles::Slot(_) => return None,
        })
    }

    pub fn pane(&self) -> Option<&Pane> {
        self.way().map(|w| w.4)
    }

    /// The slots in reading order, with where they stand.
    pub fn slots(&self) -> Vec<(String, &S)> {
        fn go<'a, S>(t: &'a Tiles<S>, at: String, out: &mut Vec<(String, &'a S)>) {
            match (t.way(), t) {
                (Some((word, l, ..)), _) => l.iter().enumerate().for_each(|(i, x)| go(x, format!("{at}/{word}/{i}"), out)),
                (None, Tiles::Slot(s)) => out.push((at, s)),
                _ => {}
            }
        }
        let mut out = vec![];
        go(self, String::new(), &mut out);
        out
    }

    /// There must be as many shares as slots, and together they make 1.
    pub fn check(&self, at: &str, out: &mut Vec<Problem>) {
        let Some((word, l, share, shares, _)) = self.way() else { return };
        let mut odd = |say: String| out.push(Problem { grade: Grade::Odd, at: format!("{at}/{share}"), say });
        let sum = shares.iter().sum::<f64>();
        if !shares.is_empty() && shares.len() != l.len() {
            odd(format!("{word} has {}, but {} {share}; they are taken as even", crate::schema::count(l.len(), "slot"), shares.len()));
        } else if !shares.is_empty() && (sum - 1.0).abs() > 0.02 {
            odd(format!("the {share} make {sum:.2} together instead of 1; they are scaled to fit"));
        }
        for (i, t) in l.iter().enumerate() {
            t.check(&format!("{at}/{word}/{i}"), out);
        }
    }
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
        /// How many lines high a field is.
        lines: Option<u32>,
        /// How a graph or a list is shown.
        r#as: Option<String>,
        /// Little arrows beside it, to go up and down.
        arrows: Option<Arrows>,
        /// A larger, round button with only an icon.
        big: bool,
        /// Drawn around a circle instead of along a line.
        round: bool,
        /// Its color, where it has one of its own.
        tint: Option<Color>,
        /// What runs when it is clicked, or when its value changes.
        does: Option<Does>,
        /// More hotkeys that hold while the mouse is over it, like {"hotkey": "Ctrl+LMouse", "does": "umodo:select"}.
        keys: Vec<Hotkey>,
        /// The menu that it opens: a file, or what lies in it.
        menu: Option<Box<Menulet>>,
        /// Where its value comes from: another part ("zoom"), an info ("rating"), or a formula ("=width / 2").
        from: Option<String>,
        /// It is only there while this formula is true.
        only_if: Option<String>,
        /// Which of a doo's inputs and outputs are shown.
        shows: Vec<String>,
        /// Values for the inputs of a doo that aren't shown.
        with: Map<String, Value>,
        /// What lies in it, for a button that is a region of its own.
        inside: Option<Box<Tiles<Part>>>,
        /// The category it belongs to, shown as a badge.
        badge: Option<String>,
        /// For an automenu: where the next slots go, "right", "left", "up" or "down". Without it, where there is room.
        grows: Option<Side>,
        /// For an automenu: its first slot holds the name of its category.
        category_first: bool,
        /// Its name on the screen can be frozen while the rest scrolls.
        frozen: bool,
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
        let here = format!("{at}{here}");
        let mut say = |grade, key: &str, say: String| out.push(Problem { grade, at: if key.is_empty() { here.clone() } else { format!("{here}/{key}") }, say });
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
        } else if *m != More::default() && m.title.is_none() && m.icon.is_none() {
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
}
