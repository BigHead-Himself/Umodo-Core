//! What an app says of its things, and what somebody does with them.

use super::item::Item;
use crate::manifest::{AreaKind, Division, Edge, Panel};
use crate::say::{How, Load};
use serde::{Deserialize, Serialize};
use serde_json::Value as Json;
use std::path::PathBuf;
use umodo_formats::types::common::Head;
use umodo_formats::types::info::{Search, Seek, Show, View, ViewKind};

/// The kinds of trees that things can be browsed by.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Tree {
    #[default]
    Folders,
    Tags,
    Contexts,
}

impl Tree {
    pub fn title(self) -> &'static str {
        ["Folders", "Tags", "Contexts"][self as usize]
    }
    pub fn icon(self) -> &'static str {
        ["folder", "hash", "blend"][self as usize]
    }
    pub fn info(self) -> &'static str {
        ["folder", "tags", "contexts"][self as usize]
    }
}

/// A search that can be shown again at any time.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Saved {
    pub name: String,
    pub icon: String,
    pub about: String,
    pub seek: Seek,
    /// A view that the app brings itself.
    pub extra: Option<String>,
    /// Where it is saved. Those that an app comes with have none.
    pub path: Option<PathBuf>,
    /// The folder it is in, from the folder of all of them on: "Work/Old".
    pub folder: String,
    /// When it was made, in microseconds.
    pub made: i64,
}

impl Saved {
    /// One that comes with the app. `find`: the search; `show`: infos, with `;` between them.
    pub fn new(name: &str, icon: &str, view: ViewKind, find: &str, show: &str) -> Saved {
        let mut seek = Seek { head: Head::new("seek", 1), ..Default::default() };
        seek.search = Some(Search { find: (!find.is_empty()).then(|| find.into()), ..Default::default() });
        seek.show = show.split(';').map(str::trim).filter(|s| !s.is_empty()).map(|s| Show::Info(s.into())).collect();
        seek.view = Some(View { r#as: Some(view), ..Default::default() });
        Saved { name: name.into(), icon: icon.into(), seek, ..Default::default() }
    }
    pub fn about(mut self, s: &str) -> Self {
        self.about = s.into();
        self
    }
    fn view(&mut self) -> &mut View {
        self.seek.view.get_or_insert_with(Default::default)
    }
    pub fn sort(mut self, by: &str) -> Self {
        // "-date" is short for "date desc".
        self.view().sort = by.split(';').map(str::trim).map(|s| s.strip_prefix('-').map_or(s.to_string(), |s| format!("{s} desc"))).collect();
        self
    }
    pub fn group(mut self, by: &str) -> Self {
        self.view().group = by.split(';').map(|s| s.trim().into()).collect();
        self
    }
    pub fn size(mut self, s: f64) -> Self {
        self.view().size = Some(s);
        self
    }
    /// For graphs and lanes.
    pub fn axes(mut self, x: &str, y: &str) -> Self {
        let v = self.view();
        v.x = (!x.is_empty()).then(|| x.into());
        v.y = y.split(';').map(str::trim).filter(|s| !s.is_empty()).map(String::from).collect();
        self
    }
    pub fn color(mut self, c: &str) -> Self {
        self.view().color = Some(c.into());
        self
    }
    /// Shown by the app itself.
    pub fn extra(mut self, name: &str) -> Self {
        self.extra = Some(name.into());
        self
    }

    /// The time that its search says: "this-week".
    pub fn when(&self) -> Option<&str> {
        self.seek.search.as_ref()?.find.as_deref()?.split_whitespace().find_map(|w| w.strip_prefix("when:"))
    }

    /// What tells it from all others: its path in the folder, or its name if the app brings it.
    pub fn id(&self) -> String {
        match (&self.path, self.folder.is_empty()) {
            (None, _) => self.name.clone(),
            (_, true) => format!("{}.seek", self.name),
            _ => format!("{}/{}.seek", self.folder, self.name),
        }
    }

    /// Whether it saves the search, the infos, the view, and the panels.
    pub fn parts(&self) -> [bool; 4] {
        let s = &self.seek;
        [s.search.is_some(), !s.show.is_empty(), s.view.is_some() || self.extra.is_some(), s.ui.is_some()]
    }
    /// The type of things that it is for, as its search says.
    pub fn kind(&self) -> &str {
        if let Some(k) = &self.seek.item {
            return k;
        }
        let find = self.seek.search.as_ref().and_then(|s| s.find.as_deref()).unwrap_or("").trim_start();
        find.strip_prefix('@').and_then(|s| s.split_whitespace().next()).unwrap_or("")
    }

    /// Whether it asks for all things of its type, or of a time, or for nothing: then it is only a way to look at them.
    pub fn asks_all(&self) -> bool {
        self.seek.search.as_ref().is_none_or(|s| {
            let find = s.find.as_deref().unwrap_or("").trim();
            let rest = find.strip_prefix('@').and_then(|f| f.strip_prefix(self.kind())).unwrap_or(find).trim();
            (rest.is_empty() || rest.starts_with("when:") && !rest.contains(' ')) && s.filters.is_empty() && s.r#in.is_empty()
        })
    }
}

/// Something that the app can do with items.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Action {
    pub name: String,
    pub icon: String,
    pub title: String,
    pub keys: String,
    pub danger: bool,
    /// After a line in the menu.
    pub line: bool,
    /// Kinds of items that it is for. Without any, all.
    pub kinds: Vec<String>,
    /// What it does, for the tooltip of a button.
    pub about: String,
}

impl Action {
    pub fn new(name: &str, icon: &str, title: &str, keys: &str) -> Action {
        Action { name: name.into(), icon: icon.into(), title: title.into(), keys: keys.into(), ..Default::default() }
    }
    pub fn line(mut self) -> Self {
        self.line = true;
        self
    }
    pub fn about(mut self, s: &str) -> Self {
        self.about = s.into();
        self
    }
    pub fn danger(mut self) -> Self {
        self.danger = true;
        self
    }
    pub fn only(mut self, kinds: &[&str]) -> Self {
        self.kinds = kinds.iter().map(|k| k.to_string()).collect();
        self
    }
}

/// What somebody did, for the app to carry out.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
#[non_exhaustive]
pub enum Did {
    Open(Item, How),
    /// An action of the app, or one that all have: "new", "duplicate", "delete", "hide", "toggle", "copy", "cut", "paste".
    Act(String, Vec<Item>),
    /// An info gets another value.
    Set(Vec<String>, String, Json),
    /// Things go to another folder, tag or context. True: they stay where they were too.
    Move(Vec<String>, Tree, String, bool),
    /// Something else was dropped on a place in a tree, or on the results ("").
    Dropped(Load, Tree, String),
    /// Something else is selected.
    Picked,
    /// What the area is saved with has changed.
    Changed,
    NewFolder(Tree, String),
    /// The panels of the area are as this says.
    Arrange(Json),
    /// Back to what was open when this one was saved: `umodo_explore::mini::hop_to` says what.
    Hop(Box<Saved>),
}

/// An area with results and the usual panels around it. `right`: the sections at the right, those of the app first.
pub fn area(name: &str, title: &str, icon: &str, about: &str, trees: &[Tree], right: &[&str]) -> AreaKind {
    let mut left: Vec<&str> = trees.iter().map(|t| ["folders", "tags", "contexts"][*t as usize]).collect();
    left.push("filters");
    let mut l: Vec<&str> = right.to_vec();
    l.extend(["spy", "mini"].into_iter().filter(|s| !right.contains(s)));
    let r = Division::new(300.0, &l[..1]).inactive(&l[1..]).hidden(&["infos"]);
    let r = Panel::at(Edge::Right).with(r);
    AreaKind::new(name, title, icon, about)
        .gives(&["item"])
        .finds()
        .panel(Panel::at(Edge::Top).with(Division::bar("select")).with(Division::new(0.0, &["seeks"])))
        .panel(Panel::at(Edge::Left).with(Division::new(210.0, &left[..1]).inactive(&left[1..])))
        .panel(if right.is_empty() { r.closed() } else { r })
        .panel(Panel::at(Edge::Bottom).with(Division::bar("view")).closed())
}

/// A hue for a word, always the same one.
pub fn hue_of(s: &str) -> f32 {
    let h = s.bytes().fold(2166136261u32, |h, b| (h ^ b as u32).wrapping_mul(16777619));
    (h % 24) as f32 * 15.0
}
