//! Menus (`.umenu`), and what automenus send.

use super::common::{Head, Infos, Things, form, words};
use super::look::Looks;
use super::metal::{Control, Layout, Part, Sizes, Tiles, WAYS, check_metal, check_part, check_shares, is_pane, only_slots, without};
use super::run::{Call, Does, Hotkey, check_does, check_hotkey};
use crate::schema::{Grade, Problem};
use schemars::{JsonSchema, Schema, SchemaGenerator, json_schema};
use serde::de::{DeserializeOwned, Error};
use serde::{Deserialize, Deserializer, Serialize};
use serde_json::{Map, Value};
use std::borrow::Cow;

form! {
    /// A menu. Its `type` says which of `layout` (standard), `left` and `right` (wings), `pies` (shine) or `rings` holds
    /// its slots.
    Menu {
        #[serde(flatten)]
        head: Head,
        ;
        r#type: Option<MenuType>,
        /// Standard menus: how its panes and slots lie. It is as high as what is in it.
        layout: Option<Tiles<Part>>,
        /// Standard menus: how wide it is, in points. Without it, as wide as what is in it.
        width: Option<f64>,
        /// Standard menus without a `width`: how wide it can get, in points.
        max_width: Option<f64>,
        /// The round slot in the middle of a radial menu.
        center: Option<Part>,
        /// How wide that slot is, in points.
        center_size: Option<f64>,
        /// Wings: the faces of the left side, from top to bottom.
        left: Vec<Face>,
        /// Wings: the faces of the right side, from top to bottom.
        right: Vec<Face>,
        /// Shine: the pies, clockwise from the top. All are as large as each other.
        pies: Vec<Pie>,
        /// Rings, from the inside out.
        rings: Vec<Ring>,
        /// Rings: parts of the circle that stay one block from some ring outwards.
        slices: Vec<Slice>,
        /// How far a radial menu is turned, in degrees clockwise.
        turn: Option<f64>,
        /// Letters stay upright in a menu that is turned, for scripts that can be written downwards.
        upright: bool,
        /// The automenus that fill parts of it. A slot {"auto": "recent"} is where the one called "recent" grows. It has its
        /// pane or its band to itself.
        autos: Things<Auto>,
        /// Menus that are attached to one of its slots or edges, and move with it. A standard menu that is to stand beside
        /// another one is a menu of its own, too, and is attached to its edge.
        joined: Vec<Joined>,
        /// Where it appears.
        place: Option<Place>,
        /// How it looks: a .ulook file, or the changes for this menu alone.
        look: Option<Look>,
        /// It stays open after something was clicked.
        stays: bool,
        /// Hotkeys that hold anywhere on the screen while it is open. Those that only hold over some of its items are the
        /// `keys` of a slot, of a category or of an automenu.
        keys: Vec<Hotkey>,
    }

    /// Wings: a face, which is a part of one side.
    Face {
        /// Its steps, from top to bottom. Each holds its slots from the middle outwards: {"row": […]}, or a single slot.
        steps: Vec<Band<Slots>>,
        ;
        /// Its share of the side. Without it, all are as large as each other.
        share: Option<f64>,
        /// Whether the steps are at its top, its bottom or its center.
        align: Option<Align>,
        /// The most steps, for a face that an automenu fills. More are scrolled.
        most: Option<u32>,
    }

    /// Shine: a pie. The heads are near the middle, the rays outside of them.
    Pie {
        ;
        /// Its rays, next to each other, clockwise. Each holds its slots from the inside out: {"row": […]}, or a single slot.
        rays: Vec<Band<Slots>>,
        /// Its heads, from the inside out. Each holds its slots clockwise: {"row": […]}, or a single slot.
        heads: Vec<Band<Slots>>,
        /// The most slots of a ray or a head, before an automenu begins another one.
        most: Option<u32>,
    }

    /// Rings: a ring.
    Ring {
        /// Its curves, clockwise. Each holds its slots clockwise: {"row": […]}, or a single slot.
        curves: Vec<Band<Curve>>,
        ;
        /// How thick its curves are, in points. Without it, as thick as what is in them.
        height: Option<f64>,
    }

    /// Wings and shine: a step, a ray or a head with several slots.
    Slots {
        /// Its slots.
        #[serde(deserialize_with = "in_band")]
        #[schemars(with = "Vec<BandSlot>")]
        row: Vec<Part>,
        ;
        /// The share of the length that each gets, like [0.6, 0.4]. Only if the user set them.
        widths: Vec<f64>,
        /// "fit": each slot is as long as what is in it. Without it, all are as long as each other.
        sizes: Option<Sizes>,
    }

    /// Rings: a curve. Those that touch each other, with no edge of a slice between them, are one path, and as thick as the
    /// thickest of them.
    Curve {
        /// Its slots, clockwise.
        #[serde(deserialize_with = "in_band")]
        #[schemars(with = "Vec<BandSlot>")]
        row: Vec<Part>,
        ;
        /// Where it begins and ends on the circle: 0 is at the top, 0.25 at the right. Without it, the curves share the
        /// ring evenly.
        arc: Option<[f64; 2]>,
        /// How thick it is, in points, if not as thick as its ring says.
        height: Option<f64>,
        /// The share of the length that each slot gets, like [0.6, 0.4]. Only if the user set them.
        widths: Vec<f64>,
        /// "fit": each slot is as long as what is in it. Without it, all are as long as each other.
        sizes: Option<Sizes>,
    }

    /// Rings: a slice. What lies outside of its first ring stays within its edges.
    Slice {
        /// Where it begins and ends on the circle: 0 is at the top, 0.25 at the right.
        arc: [f64; 2],
        ;
        /// The ring that it begins at, from 0.
        ring: Option<u32>,
        /// The most rings that an automenu makes in it.
        most: Option<u32>,
    }

    /// An automenu that is used in a menu: what finds the things, and what is done with them.
    Auto {
        /// The name by which the slots speak of it.
        auto: String,
        /// The program or doo that finds the things, and sends them.
        runs: Does,
        ;
        /// What each slot looks like that it makes. "{title}", "{icon}", "{file}" and the names of infos stand for
        /// what was found: {"button": "{title}", "icon": "{icon}"}.
        slot: Option<Part>,
        /// What happens with a thing when it is clicked, if the automenu doesn't say so itself.
        does: Option<Does>,
        /// More hotkeys over each of its slots.
        keys: Vec<Hotkey>,
        /// What the things are sorted into. A slot with `shows` has only some of them: a menu can have several towers of one
        /// automenu.
        categories: Vec<Category>,
        /// Categories that nothing belongs to are shown, too.
        empty: bool,
        /// The order, by infos: ["rating desc", "title"].
        sort: Vec<String>,
        /// The most things that are shown.
        most: Option<u32>,
        /// It runs again each time the menu opens. Without it, it keeps running, and what it sent last is shown at once.
        fresh: bool,
    }

    /// A category of an automenu, and what belongs to it.
    Category {
        /// Its name.
        category: String,
        ;
        icon: Option<String>,
        /// Its color, where it has one of its own.
        tint: Option<super::common::Color>,
        /// What belongs to it: programs, like "firefox.exe", names of files, or titles.
        entries: Vec<String>,
        /// Everything that belongs to no other category.
        rest: bool,
        /// More hotkeys over each of its things.
        keys: Vec<Hotkey>,
    }

    /// A menu attached to this one.
    Joined {
        /// The other menu's file.
        menu: String,
        ;
        /// The slot that it is attached to, by its `name`.
        slot: Option<String>,
        /// Or the edge.
        edge: Option<super::work::Edge>,
        /// It opens only when the mouse is over that slot. Without it, both open together.
        on_hover: bool,
    }

    /// Where a menu appears.
    Place {
        ;
        at: Option<At>,
        /// How far from there, in points to the right and down.
        offset: Option<[f64; 2]>,
        /// Which point of the menu goes there: "center", "top", "bottom", "left", "right", "top-left", and so on.
        by: Option<String>,
        /// For "monitor": which one, by its name or its place from left to right. For "window" and "region": the program,
        /// like "blender.exe".
        of: Option<String>,
        /// For "region": which part of the program's window, as its bridge names it.
        region: Option<String>,
        /// For "monitor", "window" and "region": where on it, as shares: [0.5, 0.5] is its center.
        spot: Option<[f64; 2]>,
        /// The mouse stays where it is, even if there isn't enough room for the menu around it.
        leave_mouse: bool,
        /// How much the menu that opened this one is dimmed, from 0 to 1.
        dim: Option<f64>,
    }

    /// What an automenu sends, as one JSON object. How much it says is up to it: only what was found; or items with
    /// their icons, sizes and order; or also what they do; or whole menus.
    Autos {
        #[serde(flatten)]
        head: Head,
        ;
        /// What was found: paths, or items with infos.
        found: Vec<Item>,
        /// Whole menus, for an automenu that makes the menu itself.
        menus: Vec<Menu>,
        /// What went wrong, for people.
        problem: Option<String>,
    }

    /// Something that an automenu found.
    Thing {
        ;
        /// What people see. Without it, the file's name.
        title: Option<String>,
        /// The file or folder that it is.
        file: Option<String>,
        icon: Option<String>,
        tip: Option<String>,
        infos: Infos,
        /// The category it belongs to.
        category: Option<String>,
        /// How much room it takes, compared with the others: 2 is twice as much.
        size: Option<f64>,
        /// What happens when it is clicked.
        does: Option<Does>,
        /// Values for what is done with it.
        with: Map<String, Value>,
        /// More hotkeys over it.
        keys: Vec<Hotkey>,
        /// It is shown, but can't be used.
        off: bool,
    }
}

words! {
    MenuType {
        /// Rectangles of rows and columns.
        Standard,
        /// Straight steps to the left and right of a circle.
        Wings,
        /// Rays around a circle, as from a sun.
        Shine,
        /// Curves in rings around a circle.
        Rings,
    }
    Align { Center, Top, Bottom }
    At {
        /// At the mouse.
        Mouse,
        /// Where the menu that opened it appeared.
        Caller,
        /// On the other side of that menu's center.
        Opposite,
        /// Beside the item that opened it.
        Item,
        Monitor, Window, Region,
    }
}

/// How a menu looks.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(untagged)]
pub enum Look {
    File(String),
    Own(Box<Looks>),
}

/// A path, or an item with more.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(untagged)]
pub enum Item {
    File(String),
    More(Box<Thing>),
}

/// Said of panes in a radial menu.
const NO_PANES: &str = "a step, a ray, a head or a curve is a single `row` of slots";

/// A step, a ray, a head or a curve: one with several slots, or a single slot.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(untagged)]
pub enum Band<B> {
    Row(B),
    Slot(Box<Part>),
}

impl<'de, B: DeserializeOwned> Deserialize<'de> for Band<B> {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let v = Value::deserialize(d)?;
        if v.get("row").is_some() {
            return serde_json::from_value(v).map(Band::Row).map_err(D::Error::custom);
        }
        if is_pane(&v) {
            return Err(D::Error::custom(NO_PANES));
        }
        serde_json::from_value(v).map(|p| Band::Slot(Box::new(p))).map_err(D::Error::custom)
    }
}

impl<B: JsonSchema> JsonSchema for Band<B> {
    fn schema_name() -> Cow<'static, str> {
        if B::schema_name() == "Curve" { "CurveOrSlot" } else { "Band" }.into()
    }
    fn json_schema(g: &mut SchemaGenerator) -> Schema {
        json_schema!({
            "description": "{\"row\": […]} for several slots. Anything else is a single slot.",
            "anyOf": [g.subschema_for::<B>(), without::<Part>(g, &WAYS, NO_PANES)]
        })
    }
}

/// The schema of a slot in a radial menu.
pub struct BandSlot;

impl JsonSchema for BandSlot {
    fn inline_schema() -> bool {
        true
    }
    fn schema_name() -> Cow<'static, str> {
        "BandSlot".into()
    }
    fn json_schema(g: &mut SchemaGenerator) -> Schema {
        without::<Part>(g, &WAYS, NO_PANES)
    }
}

fn in_band<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<Part>, D::Error> {
    only_slots(d, NO_PANES)
}

impl<B> Band<B> {
    /// Its slots, with where they stand in it.
    fn slots<'a>(&'a self, of: impl Fn(&'a B) -> &'a Vec<Part>) -> Vec<(String, &'a Part)> {
        match self {
            Band::Row(b) => of(b).iter().enumerate().map(|(i, p)| (format!("/row/{i}"), p)).collect(),
            Band::Slot(p) => vec![(String::new(), p)],
        }
    }
}

impl Menu {
    pub fn check(&self, out: &mut Vec<Problem>) {
        let kind = self.r#type.unwrap_or_default();
        let mut slots: Vec<(String, &Part)> = vec![];
        // Panes and bands with several slots, for automenus.
        let mut shared: Vec<(String, &[Part])> = vec![];
        if let Some(t) = &self.layout {
            check_metal(t, "/layout", out);
            slots.extend(t.slots().into_iter().map(|(at, p)| (format!("/layout{at}"), p)));
            shared.extend(t.rows().into_iter().map(|(at, l)| (format!("/layout{at}"), l)));
        }
        let mut bands: Vec<(String, &Band<Slots>)> = vec![];
        for (side, l) in [("left", &self.left), ("right", &self.right)] {
            for (i, f) in l.iter().enumerate() {
                bands.extend(f.steps.iter().enumerate().map(|(j, b)| (format!("/{side}/{i}/steps/{j}"), b)));
            }
        }
        for (i, p) in self.pies.iter().enumerate() {
            for (word, l) in [("rays", &p.rays), ("heads", &p.heads)] {
                bands.extend(l.iter().enumerate().map(|(j, b)| (format!("/pies/{i}/{word}/{j}"), b)));
            }
        }
        for (at, b) in &bands {
            slots.extend(b.slots(|s| &s.row).into_iter().map(|(k, p)| (format!("{at}{k}"), p)));
            if let Band::Row(s) = b {
                check_shares("row", s.row.len(), "slot", "widths", &s.widths, at, out);
                shared.push((format!("{at}/row"), &s.row));
            }
        }
        for (i, r) in self.rings.iter().enumerate() {
            for (j, c) in r.curves.iter().enumerate() {
                let at = format!("/rings/{i}/curves/{j}");
                slots.extend(c.slots(|c| &c.row).into_iter().map(|(k, p)| (format!("{at}{k}"), p)));
                if let Band::Row(c) = c {
                    check_shares("row", c.row.len(), "slot", "widths", &c.widths, &at, out);
                    shared.push((format!("{at}/row"), &c.row));
                }
            }
        }
        // Those of the layout are checked already.
        slots.iter().filter(|s| !s.0.starts_with("/layout")).for_each(|(at, p)| check_part(p, at, out));
        if let Some(c) = &self.center {
            check_part(c, "/center", out);
        }
        for (word, there, of) in [
            ("layout", self.layout.is_some(), MenuType::Standard),
            ("left", !self.left.is_empty(), MenuType::Wings),
            ("right", !self.right.is_empty(), MenuType::Wings),
            ("pies", !self.pies.is_empty(), MenuType::Shine),
            ("rings", !self.rings.is_empty(), MenuType::Rings),
        ] {
            if there && of != kind {
                let name = |k| serde_json::to_value(k).ok().and_then(|v| v.as_str().map(String::from)).unwrap_or_default();
                out.push(Problem {
                    grade: Grade::Wrong,
                    at: format!("/{word}"),
                    say: format!("belongs to the type \"{}\", but this menu is \"{}\"", name(of), name(kind)),
                });
            }
        }
        for (key, there) in [("width", self.width.is_some()), ("max-width", self.max_width.is_some())] {
            if there && kind != MenuType::Standard {
                out.push(Problem { grade: Grade::Odd, at: format!("/{key}"), say: "only counts for standard menus".into() });
            } else if there && key == "max-width" && self.width.is_some() {
                out.push(Problem { grade: Grade::Odd, at: format!("/{key}"), say: "doesn't count, because `width` says how wide it is".into() });
            }
        }
        if slots.is_empty() && self.center.is_none() {
            out.push(Problem { grade: Grade::Odd, at: String::new(), say: "the menu has no slots".into() });
        }
        for (at, p) in &slots {
            if let Some(a) = p.text(Control::Auto)
                && !self.autos.good().any(|x| x.auto == a)
            {
                out.push(Problem { grade: Grade::Wrong, at: format!("{at}/auto"), say: format!("`autos` says nothing of \"{a}\"") });
            }
        }
        for (at, l) in shared.iter().filter(|s| s.1.len() > 1) {
            for (i, p) in l.iter().enumerate().filter(|p| p.1.is(Control::Auto).is_some()) {
                let a = p.text(Control::Auto).unwrap_or("");
                let say = format!("an automenu has its pane or its band to itself, but there are other slots beside \"{a}\"");
                out.push(Problem { grade: Grade::Wrong, at: format!("{at}/{i}"), say });
            }
        }
        for (i, k) in self.keys.iter().enumerate() {
            check_hotkey(k, &format!("/keys/{i}"), out);
        }
        for (i, a) in self.autos.each() {
            for (n, k) in a.keys.iter().enumerate() {
                check_hotkey(k, &format!("/autos/{i}/keys/{n}"), out);
            }
            for (n, c) in a.categories.iter().enumerate() {
                for (m, k) in c.keys.iter().enumerate() {
                    check_hotkey(k, &format!("/autos/{i}/categories/{n}/keys/{m}"), out);
                }
            }
            check_does(&a.runs, &format!("/autos/{i}/runs"), out);
            if let Some(p) = &a.slot {
                check_part(p, &format!("/autos/{i}/slot"), out);
            }
            for (n, c) in a.categories.iter().enumerate().filter(|(n, c)| a.categories[..*n].iter().any(|x| x.category == c.category)) {
                out.push(Problem { grade: Grade::Wrong, at: format!("/autos/{i}/categories/{n}/category"), say: format!("there are two categories \"{}\"", c.category) });
            }
            for (at, p) in slots.iter().filter(|(_, p)| p.text(Control::Auto) == Some(&a.auto)) {
                for s in p.more.shows.iter().filter(|s| !a.categories.is_empty() && !a.categories.iter().any(|c| c.category == **s)) {
                    out.push(Problem { grade: Grade::Wrong, at: format!("{at}/shows"), say: format!("\"{}\" has no category \"{s}\"", a.auto) });
                }
            }
            if !slots.iter().any(|(_, p)| p.text(Control::Auto) == Some(&a.auto)) && self.center.as_ref().and_then(|p| p.text(Control::Auto)) != Some(&a.auto) {
                out.push(Problem { grade: Grade::Odd, at: format!("/autos/{i}"), say: format!("no slot is for it: {{\"auto\": \"{}\"}}", a.auto) });
            }
        }
        for (i, j) in self.joined.iter().enumerate() {
            if let Some(s) = j.slot.as_ref().filter(|s| !slots.iter().any(|(_, p)| p.more.name.as_ref() == Some(s))) {
                out.push(Problem { grade: Grade::Wrong, at: format!("/joined/{i}/slot"), say: format!("no slot has the `name` \"{s}\"") });
            }
        }
        if let Some(Look::Own(l)) = &self.look {
            l.check("/look", out);
        }
    }
}

/// For messages about what a call needs.
pub fn plain(call: &Call) -> String {
    call.kinds().join(", ")
}
