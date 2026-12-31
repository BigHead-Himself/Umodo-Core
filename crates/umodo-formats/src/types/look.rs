//! Themes (`.ulook`), and the looks that a single menu brings with it.

use super::common::{Color, Head, form, words};
use crate::schema::{Grade, Problem};
use serde_json::{Map, Value};
use std::collections::BTreeMap;

form! {
    /// A theme. It says only what is different from the one it starts from.
    Theme {
        #[serde(flatten)]
        head: Head,
        #[serde(flatten)]
        look: Looks,
        ;
        /// The theme that it starts from, by its file or its name. Without it, Umodo's own dark or light one.
        base: Option<String>,
        scheme: Option<Scheme>,
    }

    /// Colors, shapes and fonts.
    #[schemars(inline)]
    Looks {
        ;
        /// The colors that everything is drawn with, by their names. See `formats/look.md` for all of them.
        colors: BTreeMap<String, Color>,
        /// Rounding, borders, shadows and the like, by their names.
        shape: Shape,
        fonts: Fonts,
        /// Changes for one kind of control or part, by its name: {"progress": {"done": "#00ff00"}}.
        parts: BTreeMap<String, Map<String, Value>>,
        /// Changes for one place, by its app and its name: {"explorer/contents": {"active-icon": "#ff0000"}}.
        places: BTreeMap<String, Map<String, Value>>,
        /// What is behind it. For menus.
        background: Option<Background>,
    }

    Shape {
        ;
        /// How round corners are, in points.
        round: Option<f64>,
        /// How thick borders are, in points.
        border: Option<f64>,
        /// How far raised things stand out: 0 is flat, 1 is a lot.
        bevel: Option<f64>,
        /// How strongly lit things glow, from 0 to 1.
        glow: Option<f64>,
        /// How dark shadows are, from 0 to 1.
        shadow: Option<f64>,
        /// How see-through surfaces are: 1 is not at all.
        solid: Option<f64>,
        /// How much room there is around things: 1 is normal.
        room: Option<f64>,
        /// How strongly tags and groups are tinted with their colors, from 0 to 1.
        tint: Option<f64>,
    }

    /// Fonts are written with their name, thickness and size: "Segoe UI Semibold 16". Several names, separated by commas,
    /// are tried in this order.
    Fonts {
        ;
        text: Option<String>,
        title: Option<String>,
        /// For code.
        mono: Option<String>,
        small: Option<String>,
    }

    /// What is behind a menu.
    Background {
        ;
        color: Option<Color>,
        /// A picture file, or "screen" for what was on the screen.
        picture: Option<String>,
        /// How blurred it is, in points.
        blur: Option<f64>,
        /// How dark it is made, from 0 to 1.
        dark: Option<f64>,
        /// It covers this much.
        covers: Option<Covers>,
    }
}

words! {
    Scheme { Dark, Light }
    Covers { Menu, Monitor, Screen }
}

/// The names of the colors, and what they are for.
pub const COLORS: &[(&str, &str)] = &[
    ("bg", "the lowest surface"),
    ("main", "the main parts of areas, between the panels"),
    ("panel", "panels"),
    ("raised", "what lies on a panel"),
    ("raised-2", "what lies on that"),
    ("inset", "what is set into a panel, like fields"),
    ("inset-2", "what is set into that"),
    ("hover", "what the mouse is over"),
    ("row-hover", "the row of a list that the mouse is over"),
    ("border", "borders"),
    ("border-strong", "borders that must be seen"),
    ("text", "text"),
    ("text-2", "less important text"),
    ("text-strong", "titles"),
    ("muted", "text that is out of use"),
    ("faint", "hints in empty fields"),
    ("accent", "the main color: what is chosen or on"),
    ("accent-2", "the second one"),
    ("accent-light", "the main color as text"),
    ("accent-2-light", "the second one as text"),
    ("accent-ink", "text on the main color, where it is light"),
    ("on-accent", "text on the main color"),
    ("minor", "a third color, for what is less important"),
    ("minor-strong", "the same, stronger"),
    ("minor-dim", "the same, weaker"),
    ("danger", "what deletes"),
    ("danger-text", "the same as text"),
    ("ok", "what went well"),
    ("star", "ratings"),
    ("star-off", "ratings that are empty"),
    ("support", "calls for support"),
    ("support-text", "text on those"),
    ("support-light", "the same, lighter"),
    ("progress", "progress bars"),
    ("done", "progress bars that are full"),
    ("folder", "folders"),
    ("scroll-thumb", "the handle of a scrollbar"),
    ("scroll-thumb-hover", "the same under the mouse"),
    ("switch-track", "the groove of a switch"),
    ("switch-knob", "its knob"),
    ("ink", "text on tags"),
    ("chip-ink", "text on small colored labels"),
    ("shade", "shadows"),
    ("backdrop", "what is dimmed behind a window"),
    ("glow-color", "the glow"),
    ("tooltip", "tooltips"),
    ("tooltip-border", "their outer border"),
    ("app", "app areas and panes: their bullets and what is active in them"),
    ("app-line", "their borders next to the mouse"),
    ("app-bar", "the tab bars of app areas"),
    ("app-panel", "the panels of app areas"),
    ("inner", "inner areas and slots: their bullets and what is active in them"),
    ("inner-line", "their borders next to the mouse"),
    ("inner-bar", "the tab bars of inner areas"),
    ("inner-panel", "the panels of inner areas"),
    ("box", "boxes: their bullets"),
    ("box-line", "their borders next to the mouse"),
];

impl Looks {
    pub fn check(&self, at: &str, out: &mut Vec<Problem>) {
        for k in self.colors.keys().filter(|k| !k.contains(':') && !COLORS.iter().any(|c| c.0 == *k)) {
            let near = crate::query::words::closest(k, COLORS.iter().map(|c| c.0)).map_or(String::new(), |c| format!("; did you mean \"{c}\"?"));
            out.push(Problem { grade: Grade::Unknown, at: format!("{at}/colors/{k}"), say: format!("there is no color called \"{k}\"{near}") });
        }
    }
}
