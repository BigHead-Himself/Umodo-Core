//! Menus (`.umenu`), and what automenus send.

use super::common::{Head, Infos, Things, form, words};
use super::look::Looks;
use super::metal::{Part, Sizes, Tiles, check_metal};
use super::run::{Call, Does, Hotkey, check_does};
use crate::schema::{Grade, Problem};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

form! {
    /// A menu. Its `type` says which of `layout` (standard), `left` and `right` (wings), `pies` (shine) or `rings` holds
    /// its slots.
    Menu {
        #[serde(flatten)]
        head: Head,
        ;
        r#type: Option<MenuType>,
        /// Standard menus: how the slots lie. {"beside": […]} at the top makes towers next to each other, each of
        /// which can have a `width`.
        layout: Option<Tiles<Part>>,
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
        /// The automenus that fill parts of it. A slot {"auto": "recent"} is where the one called "recent" grows.
        autos: Things<Auto>,
        /// Menus that are attached to it and move with it.
        joined: Vec<Joined>,
        /// Where it appears.
        place: Option<Place>,
        /// How it looks: a .ulook file, or the changes for this menu alone.
        look: Option<Look>,
        /// It stays open after something was clicked.
        stays: bool,
    }

    /// Wings: a face, which is a part of one side.
    Face {
        /// Its steps, from top to bottom. Each holds its slots from the middle outwards.
        steps: Vec<Vec<Part>>,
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
        /// Its rays, next to each other, clockwise. Each holds its slots from the inside out.
        rays: Vec<Vec<Part>>,
        /// Its heads, from the inside out. Each holds its slots clockwise.
        heads: Vec<Vec<Part>>,
        /// The most slots of a ray or a head, before an automenu begins another one.
        most: Option<u32>,
    }

    /// Rings: a ring.
    Ring {
        /// Its curves, clockwise. Neighbors with the same `path` share out the room between them.
        curves: Vec<Curve>,
        ;
        /// How thick the ring is, in points.
        height: Option<f64>,
    }

    /// Rings: a curve.
    Curve {
        /// Its slots, clockwise.
        curve: Vec<Part>,
        ;
        /// Where it begins and ends on the circle: 0 is at the top, 0.25 at the right. Without it, the curves share the
        /// ring evenly.
        arc: Option<[f64; 2]>,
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
        slot: Option<Box<Tiles<Part>>>,
        /// What happens with a thing when it is clicked, if the automenu doesn't say so itself.
        does: Option<Does>,
        /// More hotkeys over each of its slots.
        keys: Vec<Hotkey>,
        /// The order, by infos: ["rating desc", "title"].
        sort: Vec<String>,
        /// The most things that are shown.
        most: Option<u32>,
        /// It runs again each time the menu opens. Without it, it keeps running, and what it sent last is shown at once.
        fresh: bool,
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

impl Menu {
    pub fn check(&self, out: &mut Vec<Problem>) {
        let kind = self.r#type.unwrap_or_default();
        let mut slots: Vec<(String, &Part)> = vec![];
        if let Some(t) = &self.layout {
            check_metal(t, "/layout", out);
            slots.extend(t.slots().into_iter().map(|(at, p)| (format!("/layout{at}"), p)));
        }
        for (side, l) in [("left", &self.left), ("right", &self.right)] {
            for (i, f) in l.iter().enumerate() {
                for (j, s) in f.steps.iter().enumerate() {
                    slots.extend(s.iter().enumerate().map(|(k, p)| (format!("/{side}/{i}/steps/{j}/{k}"), p)));
                }
            }
        }
        for (i, p) in self.pies.iter().enumerate() {
            for (word, l) in [("rays", &p.rays), ("heads", &p.heads)] {
                for (j, s) in l.iter().enumerate() {
                    slots.extend(s.iter().enumerate().map(|(k, p)| (format!("/pies/{i}/{word}/{j}/{k}"), p)));
                }
            }
        }
        for (i, r) in self.rings.iter().enumerate() {
            for (j, c) in r.curves.iter().enumerate() {
                slots.extend(c.curve.iter().enumerate().map(|(k, p)| (format!("/rings/{i}/curves/{j}/curve/{k}"), p)));
            }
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
        if slots.is_empty() && self.center.is_none() {
            out.push(Problem { grade: Grade::Odd, at: String::new(), say: "the menu has no slots".into() });
        }
        for (at, p) in &slots {
            if let Some(a) = p.text(super::metal::Control::Auto)
                && !self.autos.good().any(|x| x.auto == a)
            {
                out.push(Problem { grade: Grade::Wrong, at: format!("{at}/auto"), say: format!("`autos` says nothing of \"{a}\"") });
            }
        }
        for (i, a) in self.autos.each() {
            check_does(&a.runs, &format!("/autos/{i}/runs"), out);
            if !slots.iter().any(|(_, p)| p.text(super::metal::Control::Auto) == Some(&a.auto))
                && self.center.as_ref().and_then(|p| p.text(super::metal::Control::Auto)) != Some(&a.auto)
            {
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
