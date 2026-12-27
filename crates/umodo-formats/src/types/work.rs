//! Workspaces: how windows, areas and panels are arranged, and what is in them (`.uwork`). Saved searches, boxes and
//! canvases use the same words for the parts of apps that they show.

use super::common::{Head, Link, form, words};
use super::metal::Tiles;
use crate::schema::{Grade, Problem};
use serde_json::{Map, Value};
use std::collections::BTreeMap;

form! {
    /// A workspace: everything, one app's area, one inner area, or a panel. One of `windows`, `tiles` and `panel` says
    /// which.
    Work {
        #[serde(flatten)]
        head: Head,
        ;
        /// All windows.
        windows: Vec<Window>,
        /// The areas of one app, or one area alone.
        tiles: Option<Tiles<Area>>,
        /// One panel.
        panel: Option<Panel>,
        hotkey: Option<String>,
        /// What isn't named here is closed when the workspace is restored. Without it, it stays.
        alone: bool,
    }

    /// A window.
    Window {
        ;
        title: Option<String>,
        /// Which monitor, by its name or its place from left to right: "1".
        monitor: Option<String>,
        /// Its upper left corner on that monitor, as shares of it: [0, 0] is the monitor's own.
        at: Option<[f64; 2]>,
        /// Its size, as shares of the monitor: [0.5, 1] is its left or right half.
        size: Option<[f64; 2]>,
        state: Option<WindowState>,
        /// Its tabs, from left to right.
        tabs: Vec<Tab>,
        /// Which tab is open, from 0.
        tab: Option<u32>,
        /// What it shows, if it has no tabs.
        tiles: Option<Tiles<Area>>,
        /// For the window of another program: which one ("zotero.exe"), and what is open in it.
        app: Option<String>,
        opens: Option<Link>,
    }

    /// A tab.
    Tab {
        /// What it shows.
        tiles: Tiles<Area>,
        ;
        title: Option<String>,
        icon: Option<String>,
    }

    /// An inner area: a part of an app that fills a slot. {} is an empty one, which offers the areas to choose from.
    Area {
        ;
        /// Its name: "Contents", "Canvas", "Page".
        area: Option<String>,
        /// The app that it comes from, if the pane around it doesn't say so.
        app: Option<String>,
        /// The part of it that fills it, with the rest hidden: "main", or a section of a panel, "left/Info Selector".
        part: Option<String>,
        /// The file, folder or item that it shows.
        opens: Option<Link>,
        /// Its tabs, each with what it shows.
        tabs: Vec<Link>,
        tab: Option<u32>,
        /// Its panels, by their edges.
        panels: BTreeMap<String, Panel>,
        /// Areas and panels with the same word here follow each other: what is chosen in one shows in the others.
        link: Option<String>,
        /// What else the app needs to open it as it was: the search that was typed, the zoom, the scroll.
        state: Map<String, Value>,
        /// Lines of default metal instead of an app's area.
        #[serde(rename = "metal")]
        metal: Option<Box<Tiles<super::metal::Part>>>,
    }

    /// A panel at an edge.
    Panel {
        ;
        /// The panel's app and area, for a panel that is saved alone.
        app: Option<String>,
        area: Option<String>,
        /// "left", "right", "top" or "bottom", for a panel that is saved alone.
        side: Option<Edge>,
        /// Folded away.
        closed: bool,
        /// How wide it is, or how high, in points.
        size: Option<f64>,
        /// Which of its tabs is open, by its name.
        tab: Option<String>,
        /// Its sections, from the first to the last.
        sections: Vec<Section>,
    }

    /// A section of a panel.
    Section {
        /// Its name: "Info Selector".
        section: String,
        ;
        /// The app or plugin that it comes from, if not from the area's own.
        app: Option<String>,
        closed: bool,
        /// How high it is, in points.
        size: Option<f64>,
        link: Option<String>,
        state: Map<String, Value>,
    }
}

words! {
    WindowState { Normal, Maximized, FullScreen, Minimized }
    Edge { Left, Right, Top, Bottom }
}

pub fn check_areas(t: &Tiles<Area>, at: &str, out: &mut Vec<Problem>) {
    t.check(at, out);
    for (here, a) in t.slots() {
        for side in a.panels.keys().filter(|k| !matches!(k.as_str(), "left" | "right" | "top" | "bottom")) {
            out.push(Problem { grade: Grade::Wrong, at: format!("{at}{here}/panels/{side}"), say: "a panel is at the left, right, top or bottom".into() });
        }
        if a.tab.is_some_and(|t| t as usize >= a.tabs.len().max(1)) {
            out.push(Problem {
                grade: Grade::Odd,
                at: format!("{at}{here}/tab"),
                say: format!("there are only {}, counted from 0", crate::schema::count(a.tabs.len(), "tab")),
            });
        }
        if let Some(m) = &a.metal {
            super::metal::check_metal(m, &format!("{at}{here}/metal"), out);
        }
    }
}

impl Work {
    pub fn check(&self, out: &mut Vec<Problem>) {
        let n = usize::from(!self.windows.is_empty()) + usize::from(self.tiles.is_some()) + usize::from(self.panel.is_some());
        if n != 1 {
            out.push(Problem {
                grade: Grade::Wrong,
                at: String::new(),
                say: "needs one of `windows`, `tiles` or `panel`, which say what the workspace is of".into(),
            });
        }
        if let Some(t) = &self.tiles {
            check_areas(t, "/tiles", out);
        }
        for (i, w) in self.windows.iter().enumerate() {
            if let Some(t) = &w.tiles {
                check_areas(t, &format!("/windows/{i}/tiles"), out);
            }
            for (j, t) in w.tabs.iter().enumerate() {
                check_areas(&t.tiles, &format!("/windows/{i}/tabs/{j}/tiles"), out);
            }
            if w.tab.is_some_and(|t| t as usize >= w.tabs.len().max(1)) {
                out.push(Problem {
                    grade: Grade::Odd,
                    at: format!("/windows/{i}/tab"),
                    say: format!("there are only {}, counted from 0", crate::schema::count(w.tabs.len(), "tab")),
                });
            }
        }
        if let Some(Err(e)) = self.hotkey.as_deref().map(crate::keys::Keys::read) {
            out.push(Problem { grade: Grade::Wrong, at: "/hotkey".into(), say: e });
        }
    }
}
