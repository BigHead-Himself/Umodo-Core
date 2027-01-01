//! Text with boxes (`.boxy`, `.stak`): one line of JSON per block, in reading order.

use super::common::{Color, Empty, Head, Infos, Link, form, words};
use super::look::Fonts;
use super::metal::{Fold, Inner, Layout, NO_ROWS, Part, Tiles, Way, check_metal, layout};
use super::work::Ui;
use crate::schema::{Grade, Problem};
use schemars::{JsonSchema, Schema, SchemaGenerator, json_schema};
use serde::de::Error;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use serde_json::{Map, Value};
use std::borrow::Cow;

/// Text: a plain one, or a list of pieces, some of which are formatted or are controls.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(untagged)]
pub enum Rich {
    Plain(String),
    Pieces(Vec<Piece>),
}

impl Default for Rich {
    fn default() -> Self {
        Rich::Plain(String::new())
    }
}

impl From<&str> for Rich {
    fn from(s: &str) -> Rich {
        Rich::Plain(s.into())
    }
}

/// A piece of text.
#[derive(Clone, Debug, PartialEq)]
pub enum Piece {
    Text(String),
    Styled(Style, Rich, StyleMore),
    /// A control in the text.
    Part(Box<Part>),
}

macro_rules! styles {
    ($($id:ident $word:literal $about:literal;)*) => {
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        pub enum Style { $($id),* }
        impl Style {
            pub const ALL: &'static [Style] = &[$(Style::$id),*];
            pub fn word(self) -> &'static str { match self { $(Style::$id => $word),* } }
            pub fn about(self) -> &'static str { match self { $(Style::$id => $about),* } }
        }
    };
}

styles! {
    Bold "bold" "Bold text.";
    Italic "italic" "Italic text.";
    Underlined "underlined" "Underlined text.";
    Struck "struck" "Text that is struck through.";
    Code "code" "Code, or a file name.";
    Marked "marked" "Text on a colored ground, as from a marker. `color` says which.";
    Colored "colored" "Text in the color in `color`.";
    Small "small" "Smaller text.";
    Large "large" "Larger text.";
    Raised "raised" "Higher than the line, like the 2 in m².";
    Lowered "lowered" "Lower than the line, like the 2 in H₂O.";
    Link "link" "Text that opens what `to` says, or goes to the `part` of this file.";
    Note "note" "A footnote: a mark in the text, and this text at the bottom of the page.";
    Math "math" "A formula, written as in LaTeX.";
    Tag "tag" "A tag, without the #.";
    Info "info" "The value of this info of the box, which changes with it.";
}

form! {
    /// What else a piece can say.
    #[schemars(inline)]
    StyleMore {
        ;
        color: Option<Color>,
        /// Where a link goes.
        to: Option<Link>,
        /// Which part of it: "box=c7k2", "page=3".
        part: Option<String>,
    }
}

impl Serialize for Piece {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        match self {
            Piece::Text(t) => s.serialize_str(t),
            Piece::Part(p) => p.serialize(s),
            Piece::Styled(style, text, more) => {
                let mut m = Map::new();
                m.insert(style.word().into(), serde_json::to_value(text).map_err(serde::ser::Error::custom)?);
                if let Ok(Value::Object(o)) = serde_json::to_value(more) {
                    m.extend(o);
                }
                m.serialize(s)
            }
        }
    }
}

impl<'de> Deserialize<'de> for Piece {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        match Value::deserialize(d)? {
            Value::String(s) => Ok(Piece::Text(s)),
            Value::Object(mut m) => {
                let style = m.keys().next().and_then(|k| Style::ALL.iter().copied().find(|s| s.word() == k));
                match style {
                    Some(s) => {
                        let text = m.shift_remove(s.word()).unwrap();
                        Ok(Piece::Styled(
                            s,
                            serde_json::from_value(text).map_err(D::Error::custom)?,
                            serde_json::from_value(Value::Object(m)).map_err(D::Error::custom)?,
                        ))
                    }
                    None => Ok(Piece::Part(Box::new(serde_json::from_value(Value::Object(m)).map_err(D::Error::custom)?))),
                }
            }
            other => Err(D::Error::custom(format!("a piece of text is a text or an object, not {other}"))),
        }
    }
}

impl JsonSchema for Piece {
    fn schema_name() -> Cow<'static, str> {
        "Piece".into()
    }
    fn json_schema(g: &mut SchemaGenerator) -> Schema {
        let mut s = StyleMore::json_schema(g);
        let rich = g.subschema_for::<Rich>();
        let mut props = Map::new();
        for x in Style::ALL {
            let mut one = rich.clone().to_value();
            one["description"] = x.about().into();
            props.insert(x.word().into(), one);
        }
        if let Some(Value::Object(p)) = s.get("properties").cloned() {
            props.extend(p);
        }
        s.insert("properties".into(), Value::Object(props));
        s.insert("title".into(), "Formatted text".into());
        let part = g.subschema_for::<Part>();
        json_schema!({
            "description": "A piece of text: a plain text, a formatted one like {\"bold\": \"a third more\"}, or a control like {\"checkbox\": true}. Formatted pieces can hold pieces again.",
            "anyOf": [{"type": "string"}, s, part]
        })
    }
}

impl Rich {
    /// Only the words, for searching and for counting.
    pub fn plain(&self) -> String {
        match self {
            Rich::Plain(s) => s.clone(),
            Rich::Pieces(l) => l
                .iter()
                .map(|p| match p {
                    Piece::Text(s) => s.clone(),
                    Piece::Styled(Style::Note | Style::Info, ..) => String::new(),
                    Piece::Styled(_, r, _) => r.plain(),
                    Piece::Part(p) => p.more.title.clone().or(p.what.as_ref().and_then(|w| w.1.as_str().map(String::from))).unwrap_or_default(),
                })
                .collect(),
        }
    }
}

form! {
    /// The first line of a boxy or a stak.
    PageHead {
        #[serde(flatten)]
        head: Head,
        ;
        /// The theme of this page, by its name or its .ulook file.
        theme: Option<String>,
        fonts: Option<Fonts>,
        /// How the boxes lie on the page, by their ids, if not simply below each other:
        /// {"beside": ["b1", {"stacked": ["b2", "b3"]}]}. One that isn't named here goes below the one before it.
        boxes: Option<Boxes>,
        /// How wide the page is, in points. Without it, as wide as the area that shows it.
        width: Option<f64>,
        /// A hue from 0 to 360 that tints the box of the page on a canvas.
        tint: Option<f64>,
        /// Files in its folder that it doesn't show, such as notes that were converted to boxes.
        hides: Vec<String>,
        /// The number of its last change in its history.
        seq: Option<u64>,
    }

    /// A line. Its first key says what it is. Lines after a box belong to it, until the next box.
    Line {
        ;
        /// A box begins here. Its value is its title, "" if it has none.
        r#box: Option<Rich>,
        /// A title in the text of a box, like a heading in Markdown. It stays in its box; what should be a box of its own
        /// is a `box`.
        title: Option<Rich>,
        /// A paragraph.
        text: Option<Rich>,
        /// A point of a list.
        bullet: Option<Rich>,
        /// A point of a numbered list. The numbers are counted, not written.
        numbered: Option<Rich>,
        /// Something that somebody else said or wrote.
        quote: Option<Rich>,
        /// Code, with its line breaks.
        code: Option<String>,
        /// A small table: rows of cells.
        table: Option<Vec<Vec<Rich>>>,
        /// A line across.
        divider: Option<bool>,
        /// Controls and other default metal: panes of them, or a single one in a slot.
        metal: Option<Tiles<Part>>,
        /// Panes of the box with several slots, by their names: {"row": ["a", "b"]}, or
        /// {"beside": ["a", {"column": ["b", "c"]}]}. The lines after it say which slot they are in. What isn't in one has a
        /// pane to itself, as wide as the box, so most boxes need no such line.
        panes: Option<Tiles<Slot>>,
        /// A file, a picture, a table or a part of an app that is shown here. Its value is its title.
        embed: Option<String>,
        /// What flows between two parts on this page: the output, like "c7k2.selection". Before the dot is the ID of an embed
        /// or of a line of controls, after it the name of an output of the doo or of a control.
        wire: Option<String>,
        /// An empty slot, to keep its place.
        empty: Option<bool>,

        /// Boxes: its name in this file, four or more small letters and digits. If it is missing, Umodo fills it in. Embeds
        /// and controls have one once a wire goes to them or comes from them.
        id: Option<String>,
        /// Boxes: how deep it lies in the tree, from 1. Titles: how large it is, from 1, the largest. Bullets and numbered
        /// points: how far they are indented, from 1.
        level: Option<u32>,
        /// The slot that this line is in. A slot holds either text, which can have several lines, or a single embed, or a
        /// single control.
        slot: Option<String>,
        /// Boxes: infos of the box.
        infos: Infos,
        /// Boxes: tags of the box, without the #.
        tags: Vec<String>,
        icon: Option<String>,
        /// Boxes: folded away when the page opens.
        fold: Option<Fold>,
        /// Boxes: a theme of its own.
        theme: Option<String>,
        /// Boxes: a hue from 0 to 360 that tints it.
        #[schemars(range(min = 0, max = 360))]
        tint: Option<f64>,
        /// Embeds: the file, from the folder of this one, or an object that helps to find it again.
        file: Option<Link>,
        folder: Option<String>,
        /// Embeds: an item of Umodex, by its ID.
        item: Option<String>,
        /// Embeds: a page on the web.
        web: Option<String>,
        /// Embeds: which part of it is shown: a sheet, a page, a title in the text, a time.
        part: Option<String>,
        /// Embeds: a part of an app, as it was left: an inner area, or a whole app with its panels.
        ui: Option<Ui>,
        /// How high it is, in points. Without it, as high as what is in it. How wide it is follows from its pane.
        height: Option<f64>,
        /// Embeds: how a picture fills its place.
        fit: Option<Fit>,
        /// Embeds: only to look at.
        peek: bool,
        /// Embeds of doos: what was set for the inputs, by their names. An input that a wire goes to gets its value from
        /// there.
        with: Map<String, Value>,
        /// Embeds of doos: what came out stays as it is, even if an input changes.
        keeps: bool,
        /// Code: the language, like "rust".
        language: Option<String>,
        /// Tables: the first row holds the titles of the columns.
        header: bool,
        /// Tables: the share of the width that each column gets.
        widths: Vec<f64>,
        /// Quotes: who said it.
        by: Option<String>,
        /// Numbered points: the number that the list begins with.
        start: Option<u32>,
        /// Wires: the input that it goes to, like "t5m8.search".
        to: Option<String>,
        /// For AIs and people who read the file.
        about: Option<String>,
    }
}

words! {
    Fit {
        /// All of it is seen.
        Whole,
        /// It fills its place, and what doesn't fit is cut off.
        Fill,
        /// As large as it is.
        Actual,
    }
}

/// The name of a slot. {} is one without a name, which stays empty.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(untagged)]
pub enum Slot {
    Named(String),
    Empty(NoSlot),
}

impl Default for Slot {
    fn default() -> Self {
        Slot::Empty(NoSlot {})
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct NoSlot {}

/// How the boxes of a page lie: a box, by its id, or several beside each other or on top of each other. Each is as high as
/// what is in it.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(untagged)]
pub enum Boxes {
    Beside(BoxesBeside),
    Stacked(BoxesStacked),
    One(String),
}

/// Boxes next to each other.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct BoxesBeside {
    /// From left to right.
    pub beside: Vec<Boxes>,
    /// The share of the width that each gets, like [0.6, 0.4]. Only if the user set them.
    #[serde(default, skip_serializing_if = "Empty::empty")]
    pub widths: Vec<f64>,
}

/// Boxes on top of each other.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct BoxesStacked {
    /// From top to bottom.
    pub stacked: Vec<Boxes>,
}

layout! {
    Boxes = "Boxes";
    "beside" Beside BoxesBeside, "stacked" Stacked BoxesStacked, |
    One String, &["row", "column"], NO_ROWS;
    "How the boxes of a page lie: {\"beside\": […]}, {\"stacked\": […]}, or a box, by its id."
}

impl Layout for Boxes {
    type Slot = String;
    fn way(&self) -> Result<Way<'_, Self>, &String> {
        Ok(match self {
            Boxes::Beside(x) => Way { word: "beside", inner: Inner::Panes(&x.beside), share: "widths", shares: &x.widths },
            Boxes::Stacked(x) => Way { word: "stacked", inner: Inner::Panes(&x.stacked), share: "", shares: &[] },
            Boxes::One(s) => return Err(s),
        })
    }
}

/// The kinds of lines.
pub const LINE_KINDS: &[&str] =
    &["box", "title", "text", "bullet", "numbered", "quote", "code", "table", "divider", "metal", "panes", "embed", "wire", "empty"];

impl Line {
    pub fn kinds(&self) -> Vec<&'static str> {
        let there = [
            self.r#box.is_some(),
            self.title.is_some(),
            self.text.is_some(),
            self.bullet.is_some(),
            self.numbered.is_some(),
            self.quote.is_some(),
            self.code.is_some(),
            self.table.is_some(),
            self.divider.is_some(),
            self.metal.is_some(),
            self.panes.is_some(),
            self.embed.is_some(),
            self.wire.is_some(),
            self.empty.is_some(),
        ];
        LINE_KINDS.iter().zip(there).filter(|x| x.1).map(|x| *x.0).collect()
    }

    /// The words in it.
    pub fn plain(&self) -> String {
        let r = [&self.r#box, &self.title, &self.text, &self.bullet, &self.numbered, &self.quote].into_iter().flatten().next();
        if let Some(r) = r {
            return r.plain();
        }
        if let Some(t) = &self.table {
            return t.iter().map(|r| r.iter().map(Rich::plain).collect::<Vec<_>>().join("\t")).collect::<Vec<_>>().join("\n");
        }
        self.code.clone().or(self.embed.clone()).unwrap_or_default()
    }
}

/// What can be wrong in a page. `at` of each line is its number in the file, from 1.
pub fn check_page(head: &PageHead, lines: &[(usize, Line)], single: bool, out: &mut Vec<Problem>) {
    // The boxes in the order of their lines.
    let mut ids: Vec<&str> = vec![];
    // The slots of this box, and what is in each.
    let mut slots: Vec<(String, &str)> = vec![];
    let mut level = 0;
    let say =
        |n: usize, key: &str, grade, say: String| Problem { grade, at: if key.is_empty() { format!("line {n}") } else { format!("line {n}/{key}") }, say };
    for (n, l) in lines {
        let n = *n;
        let kinds = l.kinds();
        if kinds.len() > 1 {
            // A plugin's own kind of line may carry a text too, but that has a colon and isn't seen here.
            out.push(say(n, "", Grade::Wrong, format!("one line is one block, but this one is {}", kinds.join(" and "))));
            continue;
        }
        let Some(kind) = kinds.first() else { continue };
        if *kind == "box" {
            slots.clear();
            let new = l.level.unwrap_or(1);
            if single {
                out.push(say(n, "", Grade::Odd, "a boxy is a single box; several are a stak".into()));
            }
            if new > level + 1 && level > 0 {
                out.push(say(n, "level", Grade::Odd, format!("goes from level {level} to {new}; the box is shown at level {}", level + 1)));
            }
            level = new;
            match l.id.as_deref() {
                None => out.push(say(n, "", Grade::Odd, "the box has no id; Umodo gives it one when it opens the file".into())),
                Some(id) if ids.contains(&id) => {
                    out.push(say(n, "id", Grade::Odd, format!("another box is called \"{id}\" too; Umodo gives this one a new id")))
                }
                Some(id) => {
                    ids.push(id);
                    if id.contains(['.', '/', ' ']) {
                        out.push(say(n, "id", Grade::Wrong, "an id has only letters and digits".into()));
                    }
                }
            }
        } else if l.id.is_some() && *kind != "metal" && *kind != "embed" {
            out.push(say(n, "id", Grade::Odd, "only boxes, embeds and controls have ids".into()));
        }
        if let Some(p) = &l.panes {
            for (at, s) in p.slots() {
                if let Slot::Named(s) = s {
                    if slots.iter().any(|o| o.0 == *s) {
                        out.push(say(n, &format!("panes{at}"), Grade::Wrong, format!("the slot \"{s}\" is there twice in this box")));
                    }
                    slots.push((s.clone(), ""));
                }
            }
            let mut inner = vec![];
            p.check("", &mut inner);
            out.extend(inner.into_iter().map(|p| Problem { at: format!("line {n}/panes{}", p.at), ..p }));
        }
        if let Some(s) = &l.slot {
            // Everything that is text can follow each other in a slot.
            let holds = if matches!(*kind, "embed" | "metal" | "empty") { *kind } else { "text" };
            match slots.iter_mut().find(|o| o.0 == *s) {
                None => out.push(say(n, "slot", Grade::Wrong, format!("no `panes` line of this box names the slot \"{s}\"; the line goes below the panes"))),
                Some(o) if o.1.is_empty() || (o.1, holds) == ("text", "text") => o.1 = holds,
                Some(_) => out.push(say(
                    n,
                    "slot",
                    Grade::Wrong,
                    format!("the slot \"{s}\" is taken: it holds text, or a single embed or control. This line gets a pane of its own below"),
                )),
            }
            if l.metal.as_ref().is_some_and(|m| m.way().is_ok()) {
                out.push(say(n, "metal", Grade::Wrong, "a slot holds a single control; several stand in a line without `slot`".into()));
            }
        }
        if let Some(m) = &l.metal {
            let mut inner = vec![];
            check_metal(m, "", &mut inner);
            out.extend(inner.into_iter().map(|p| Problem { at: format!("line {n}/metal{}", p.at), ..p }));
        }
        if let Some(u) = &l.ui {
            u.check(&format!("line {n}/ui"), out);
        }
        if l.embed.is_some() && l.file.is_none() && l.folder.is_none() && l.item.is_none() && l.web.is_none() && l.ui.is_none() {
            out.push(say(n, "", Grade::Wrong, "an embed needs what it shows: `file`, `folder`, `item`, `web` or `ui`".into()));
        }
        if l.wire.is_some() != l.to.is_some() {
            out.push(say(n, "", Grade::Wrong, "a wire has an output in `wire` and an input in `to`".into()));
        }
        if let Some(t) = &l.table {
            let most = t.iter().map(Vec::len).max().unwrap_or(0);
            if t.iter().any(|r| r.len() != most) {
                out.push(say(n, "table", Grade::Odd, format!("not all rows have {}; empty cells are added", crate::schema::count(most, "cell"))));
            }
        }
    }
    if let Some(b) = &head.boxes {
        let mut inner = vec![];
        b.check("", &mut inner);
        out.extend(inner.into_iter().map(|p| Problem { at: format!("line 1/boxes{}", p.at), ..p }));
        // Which box each one is, counted from the first.
        let mut there: Vec<(usize, &str)> = vec![];
        for (at, s) in b.slots() {
            let mut say = |grade, say: String| out.push(Problem { grade, at: format!("line 1/boxes{at}"), say });
            match ids.iter().position(|id| id == s) {
                None => say(Grade::Odd, format!("no box is called \"{s}\"")),
                Some(i) if there.iter().any(|t| t.0 == i) => say(Grade::Wrong, format!("the box \"{s}\" is there twice")),
                Some(i) => {
                    if let Some(t) = there.iter().find(|t| t.0 > i) {
                        say(Grade::Odd, format!("\"{s}\" comes after \"{}\" here, but before it in the file, which is the order that it is read in", t.1));
                    }
                    there.push((i, s));
                }
            }
        }
    }
}

/// A page of several boxes.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(transparent)]
pub struct Stak(pub PageHead);

/// A single box.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(transparent)]
pub struct Boxy(pub PageHead);

/// Whether a line only holds what Umodo doesn't know, such as a plugin's own kind of line.
pub fn is_foreign(l: &Line) -> bool {
    l.kinds().is_empty() && !l.empty()
}
