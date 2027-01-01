//! Workspaces: how windows, apps, areas and panels are arranged, and what is in them (`.uwork`). Saved searches, boxes and
//! canvases use the same words for the parts of apps that they show.

use super::common::{Empty, Head, Link, form, words};
use super::metal::{Inner, Layout, NO_ROWS, Tiles, WAYS, Way, is_pane, layout, without};
use crate::schema::{Grade, Problem};
use schemars::{JsonSchema, Schema, SchemaGenerator, json_schema};
use serde::de::{DeserializeOwned, Error};
use serde::{Deserialize, Deserializer, Serialize};
use serde_json::{Map, Value, json};
use std::borrow::Cow;
use std::collections::BTreeMap;

/// How the apps in a window lie, or the areas of an app: beside each other and on top of each other.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(untagged)]
pub enum Areas<S> {
    Beside(AreasBeside<S>),
    Stacked(AreasStacked<S>),
    One(S),
}

impl<S: Default> Default for Areas<S> {
    fn default() -> Self {
        Areas::One(S::default())
    }
}

/// Next to each other.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(bound(deserialize = "S: DeserializeOwned"))]
#[schemars(rename = "{S}sBeside")]
pub struct AreasBeside<S> {
    /// From left to right.
    pub beside: Vec<Areas<S>>,
    /// The share of the width that each gets, like [0.6, 0.4]. Only if the user set them.
    #[serde(default, skip_serializing_if = "Empty::empty")]
    pub widths: Vec<f64>,
}

/// On top of each other.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(bound(deserialize = "S: DeserializeOwned"))]
#[schemars(rename = "{S}sStacked")]
pub struct AreasStacked<S> {
    /// From top to bottom.
    pub stacked: Vec<Areas<S>>,
    /// The share of the height that each gets, like [0.6, 0.4]. Only if the user set them.
    #[serde(default, skip_serializing_if = "Empty::empty")]
    pub heights: Vec<f64>,
}

layout! {
    Areas<S> = format!("LayoutOf{}s", S::schema_name());
    "beside" Beside AreasBeside<S>, "stacked" Stacked AreasStacked<S>, |
    One S, &["row", "column"], NO_ROWS;
    "How the apps in a window lie, or the areas of an app: {\"beside\": […]}, {\"stacked\": […]}, or a single one."
}

impl<S> Layout for Areas<S> {
    type Slot = S;
    fn way(&self) -> Result<Way<'_, Self>, &S> {
        Ok(match self {
            Areas::Beside(x) => Way { word: "beside", inner: Inner::Panes(&x.beside), share: "widths", shares: &x.widths },
            Areas::Stacked(x) => Way { word: "stacked", inner: Inner::Panes(&x.stacked), share: "heights", shares: &x.heights },
            Areas::One(s) => return Err(s),
        })
    }
}

form! {
    /// A workspace: what was open somewhere, and how it lay. One of `windows`, `apps`, `areas` and `panel` says of what it
    /// is one.
    Work {
        #[serde(flatten)]
        head: Head,
        ;
        /// All windows.
        windows: Vec<Window>,
        /// The apps of one window or of one of its tabs, or a single app.
        apps: Option<Areas<App>>,
        /// The inner areas of one app, or a single one.
        areas: Option<Areas<Area>>,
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
        apps: Option<Areas<App>>,
        /// For the window of another program: which one ("zotero.exe"), and what is open in it.
        app: Option<String>,
        opens: Option<Link>,
    }

    /// A tab of a window.
    Tab {
        /// What it shows.
        apps: Areas<App>,
        ;
        title: Option<String>,
        icon: Option<String>,
    }

    /// An app in a pane of a window, with its inner areas and its panels. {} is an empty pane, which offers the apps to choose
    /// from.
    App {
        ;
        /// Which one: "Explorer".
        app: Option<String>,
        /// How its inner areas lie. Without it, as the app opens.
        areas: Option<Areas<Area>>,
        /// Several apps that share the pane, as tabs. Then nothing but `tab` is said beside it.
        tabs: Vec<App>,
        /// Which tab is open, from 0.
        tab: Option<u32>,
        /// The panels that belong to the whole app, by their edges, each as its divisions from the edge inwards:
        /// {"left": [{"size": 260, "sections": [{"section": "Folders"}]}]}.
        panels: BTreeMap<String, Vec<Division>>,
        /// In a box: only this part of it is shown: a panel ("left"), a division of it ("left/1"), or a section
        /// ("left/Folders").
        part: Option<String>,
        /// What else the app needs to open it as it was.
        state: Map<String, Value>,
        /// In a box: how high it is, in points.
        height: Option<f64>,
    }

    /// An inner area: a part of an app. {} is an empty one, which offers the areas to choose from.
    Area {
        ;
        /// Its name: "Contents", "Canvas", "Page".
        area: Option<String>,
        /// The app that it comes from, if that isn't the one around it.
        app: Option<String>,
        /// The file, folder or item that it shows.
        opens: Option<Link>,
        /// Several areas that share the place, as tabs. What is said beside it holds for each of them, so one that only shows
        /// another file is {"opens": "b.stak"}.
        tabs: Vec<Area>,
        /// Which tab is open, from 0.
        tab: Option<u32>,
        /// Its own panels, by their edges, each as its divisions from the edge inwards:
        /// {"right": [{"size": 260, "sections": [{"section": "Outline"}]}]}.
        panels: BTreeMap<String, Vec<Division>>,
        /// Only this part of it is shown, and the rest is hidden: "main", a panel ("left"), a division of it ("left/1"), or a
        /// section ("left/Info Selector").
        part: Option<String>,
        /// Areas and sections with the same word here follow each other: what is chosen in one shows in the others. An empty
        /// one is linked with nothing, not even with what it would follow by itself.
        link: Option<String>,
        /// What else the app needs to open it as it was: the search that was typed, the zoom, the scroll.
        state: Map<String, Value>,
        /// Default metal instead of an app's area.
        metal: Option<Box<Tiles<super::metal::Part>>>,
        /// In a box: how high it is, in points.
        height: Option<f64>,
    }

    /// A panel that is saved alone.
    Panel {
        /// Its divisions, from the edge inwards.
        divisions: Vec<Division>,
        ;
        /// The app that it belongs to, and the inner area, if it belongs to one.
        app: Option<String>,
        area: Option<String>,
        side: Option<Edge>,
    }

    /// A division of a panel: a strip along the edge.
    Division {
        ;
        /// The sections in it, from the first to the last.
        sections: Vec<Section>,
        /// Sections that aren't in it, but have a button or a tab at its edge, by their names.
        inactive: Vec<String>,
        /// How wide it is, or how high at the top and the bottom, in points.
        size: Option<f64>,
        /// Folded away.
        closed: bool,
        /// It lies over what is beside it. Without it, it pushes that aside.
        hover: bool,
        /// Its size can't be dragged, nor that of the divisions between it and the edge. Without it, as the app has it.
        fixed: Option<bool>,
        /// It is still there when the panel is closed, as a bar with an address is. Without it, as the app has it.
        stays: Option<bool>,
    }

    /// A section of a panel.
    Section {
        ;
        /// Its name: "Info Selector".
        section: Option<String>,
        /// The app or plugin that it comes from, if not from the panel's own.
        app: Option<String>,
        /// Several sections that share the place, as tabs.
        tabs: Vec<Section>,
        /// Which tab is open, from 0.
        tab: Option<u32>,
        /// Only its header shows.
        closed: bool,
        /// How high it is, or how wide at the top and the bottom, in points.
        size: Option<f64>,
        link: Option<String>,
        state: Map<String, Value>,
    }
}

words! {
    WindowState { Normal, Maximized, FullScreen, Minimized }
    Edge { Left, Right, Top, Bottom }
}

/// Said of panes where a part of an app can stand.
const ONE_PART: &str = "this is one part of an app; several lie in the panes of a box";

/// A part of an app in a box: an inner area, or a whole app with its panels, which has the key `app` but not `area`.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(untagged)]
pub enum Ui {
    Area(Box<Area>),
    App(Box<App>),
}

impl Default for Ui {
    fn default() -> Self {
        Ui::Area(Box::default())
    }
}

impl<'de> Deserialize<'de> for Ui {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let v = Value::deserialize(d)?;
        if is_pane(&v) {
            return Err(D::Error::custom(ONE_PART));
        }
        let app = v.get("app").is_some() && v.get("area").is_none();
        if app { serde_json::from_value(v).map(Ui::App) } else { serde_json::from_value(v).map(Ui::Area) }.map_err(D::Error::custom)
    }
}

impl JsonSchema for Ui {
    fn schema_name() -> Cow<'static, str> {
        "Ui".into()
    }
    fn json_schema(g: &mut SchemaGenerator) -> Schema {
        let mut app = without::<App>(g, &["area"], "a whole app has `areas`");
        let area = without::<Area>(g, &WAYS, ONE_PART);
        app.insert("required".into(), json!(["app"]));
        json_schema!({
            "description": "A part of an app: an inner area, {\"area\": \"Contents\", \"app\": \"Explorer\"}, or a whole app with its panels, {\"app\": \"Explorer\", \"areas\": {\"area\": \"Contents\"}}.",
            "anyOf": [area, app]
        })
    }
}

impl Ui {
    pub fn check(&self, at: &str, out: &mut Vec<Problem>) {
        match self {
            Ui::Area(a) => a.check(at, out),
            Ui::App(a) => a.check(at, out),
        }
    }
}

fn check_tab(tab: Option<u32>, n: usize, at: &str, out: &mut Vec<Problem>) {
    if tab.is_some_and(|t| t as usize >= n.max(1)) {
        out.push(Problem { grade: Grade::Odd, at: format!("{at}/tab"), say: format!("there are only {}, counted from 0", crate::schema::count(n, "tab")) });
    }
}

fn check_divisions(l: &[Division], at: &str, out: &mut Vec<Problem>) {
    fn sections(l: &[Section], at: &str, out: &mut Vec<Problem>) {
        for (i, s) in l.iter().enumerate() {
            let at = format!("{at}/{i}");
            if s.section.is_none() == s.tabs.is_empty() {
                out.push(Problem { grade: Grade::Wrong, at: at.clone(), say: "a section has a name, `section`, or `tabs` with sections".into() });
            }
            check_tab(s.tab, s.tabs.len(), &at, out);
            sections(&s.tabs, &format!("{at}/tabs"), out);
        }
    }
    l.iter().enumerate().for_each(|(i, d)| sections(&d.sections, &format!("{at}/{i}/sections"), out));
}

fn check_panels(panels: &BTreeMap<String, Vec<Division>>, at: &str, out: &mut Vec<Problem>) {
    for (side, l) in panels {
        if !matches!(side.as_str(), "left" | "right" | "top" | "bottom") {
            out.push(Problem { grade: Grade::Wrong, at: format!("{at}/{side}"), say: "a panel is at the left, right, top or bottom".into() });
        }
        check_divisions(l, &format!("{at}/{side}"), out);
    }
}

impl App {
    pub fn check(&self, at: &str, out: &mut Vec<Problem>) {
        if !self.tabs.is_empty() && *self != (App { tabs: self.tabs.clone(), tab: self.tab, height: self.height, ..Default::default() }) {
            out.push(Problem {
                grade: Grade::Odd,
                at: at.into(),
                say: "an app is one of the `tabs` here, so what is said beside them belongs into one".into(),
            });
        }
        check_tab(self.tab, self.tabs.len(), at, out);
        check_panels(&self.panels, &format!("{at}/panels"), out);
        if let Some(a) = &self.areas {
            check_areas(a, &format!("{at}/areas"), out);
        }
        self.tabs.iter().enumerate().for_each(|(i, t)| t.check(&format!("{at}/tabs/{i}"), out));
    }
}

impl Area {
    pub fn check(&self, at: &str, out: &mut Vec<Problem>) {
        check_tab(self.tab, self.tabs.len(), at, out);
        check_panels(&self.panels, &format!("{at}/panels"), out);
        if let Some(m) = &self.metal {
            super::metal::check_metal(m, &format!("{at}/metal"), out);
        }
        self.tabs.iter().enumerate().for_each(|(i, t)| t.check(&format!("{at}/tabs/{i}"), out));
    }
}

fn check_apps(t: &Areas<App>, at: &str, out: &mut Vec<Problem>) {
    t.check(at, out);
    t.slots().into_iter().for_each(|(here, a)| a.check(&format!("{at}{here}"), out));
}

fn check_areas(t: &Areas<Area>, at: &str, out: &mut Vec<Problem>) {
    t.check(at, out);
    t.slots().into_iter().for_each(|(here, a)| a.check(&format!("{at}{here}"), out));
}

impl Work {
    pub fn check(&self, out: &mut Vec<Problem>) {
        let of = [!self.windows.is_empty(), self.apps.is_some(), self.areas.is_some(), self.panel.is_some()];
        if of.iter().filter(|x| **x).count() != 1 {
            out.push(Problem {
                grade: Grade::Wrong,
                at: String::new(),
                say: "needs one of `windows`, `apps`, `areas` or `panel`, which say what the workspace is of".into(),
            });
        }
        if let Some(t) = &self.apps {
            check_apps(t, "/apps", out);
        }
        if let Some(t) = &self.areas {
            check_areas(t, "/areas", out);
        }
        if let Some(p) = &self.panel {
            check_divisions(&p.divisions, "/panel/divisions", out);
        }
        for (i, w) in self.windows.iter().enumerate() {
            let at = format!("/windows/{i}");
            if let Some(t) = &w.apps {
                check_apps(t, &format!("{at}/apps"), out);
            }
            for (j, t) in w.tabs.iter().enumerate() {
                check_apps(&t.apps, &format!("{at}/tabs/{j}/apps"), out);
            }
            check_tab(w.tab, w.tabs.len(), &at, out);
        }
        if let Some(Err(e)) = self.hotkey.as_deref().map(crate::keys::Keys::read) {
            out.push(Problem { grade: Grade::Wrong, at: "/hotkey".into(), say: e });
        }
    }
}
