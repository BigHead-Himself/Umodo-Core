//! What an app says of itself before it is started: its areas, the sections of its panels, its commands and contexts.
//! Apps that are installed as packages have it as `manifest.json`.

use crate::explore::ItemType;
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Edge {
    #[default]
    Left,
    Right,
    Top,
    Bottom,
}

impl Edge {
    pub const ALL: [Edge; 4] = [Edge::Left, Edge::Right, Edge::Top, Edge::Bottom];
    /// Left or right.
    pub fn upright(self) -> bool {
        matches!(self, Edge::Left | Edge::Right)
    }
    pub fn first(self) -> bool {
        matches!(self, Edge::Left | Edge::Top)
    }
    pub fn other(self) -> Edge {
        match self {
            Edge::Left => Edge::Right,
            Edge::Right => Edge::Left,
            Edge::Top => Edge::Bottom,
            Edge::Bottom => Edge::Top,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AppKind {
    Core,
    #[default]
    Main,
    User,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "kebab-case")]
pub struct Manifest {
    /// What it is called in files and addresses: "hotkeys".
    pub name: String,
    pub title: String,
    pub icon: String,
    pub about: String,
    pub kind: AppKind,
    /// The hue of its tabs.
    pub hue: f32,
    pub areas: Vec<AreaKind>,
    /// Everything that can be in its panels, the app's own ones and those of its areas.
    pub sections: Vec<Section>,
    /// The panels of the app as a whole.
    pub panels: Vec<Panel>,
    pub commands: Vec<Command>,
    pub contexts: Vec<Context>,
    pub settings: Vec<Setting>,
    /// The kind of area it opens with; the first one if empty.
    pub start: String,
    pub accepts: Accepts,
    /// A line with hotkeys and tips at the bottom of its area.
    pub tips: Vec<String>,
    /// How many of it can be open: Umodo opens the one there is instead of another.
    pub single: bool,
    /// It runs as long as Umodo does, also while nothing of it is open. Few apps need that: the core can start an app at a time,
    /// and say which of its contexts hold, while the app doesn't run (`App::meanwhile`).
    pub awake: bool,
    /// Nearly everything in it is done with hotkeys: its buttons show them, if the settings let them.
    #[serde(default)]
    pub many_keys: bool,
    /// Keys that its areas take themselves. The cheat sheet has them beside the hotkeys.
    #[serde(default)]
    pub takes: Vec<Taken>,
    /// The contract with the core that it needs at least. 0: the one that it was made with.
    #[serde(default)]
    pub needs: u32,
    /// The first version of Umodo that has it.
    #[serde(default)]
    pub since: String,
    /// The types of things that it has. Umodo's index knows them from here on: `@recodoo` finds them in every search.
    #[serde(default, with = "crate::as_text")]
    pub types: Vec<ItemType>,
}

/// Keys that an area takes itself, because they are held or dragged with, or mean something else from one moment to the next.
/// So they are no hotkeys: nobody can give them other ones.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Taken {
    /// The folder of the cheat sheet, as that of a command.
    pub group: String,
    /// As people read them: "F2+Wheel".
    pub keys: String,
    pub does: String,
    pub about: String,
    pub area: String,
}

impl Manifest {
    pub fn new(name: &str, title: &str, icon: &str, hue: f32, about: &str) -> Manifest {
        Manifest { name: name.into(), title: title.into(), icon: icon.into(), hue, about: about.into(), ..Default::default() }
    }
    pub fn area(&self, name: &str) -> Option<&AreaKind> {
        self.areas.iter().find(|a| a.name == name)
    }
    pub fn item_type(&self, name: &str) -> Option<&ItemType> {
        self.types.iter().find(|t| t.name == name)
    }
    /// A section by its name, also by that of a further one of its kind: "mini~2".
    pub fn section(&self, name: &str) -> Option<&Section> {
        let kind = name.split('~').next().unwrap_or(name);
        self.sections.iter().find(|a| a.name == kind)
    }
    pub fn starts_with(&self) -> &str {
        if self.start.is_empty() { self.areas.first().map_or("", |a| &a.name) } else { &self.start }
    }
}

/// Whose inner areas an app lets into its own area.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Accepts {
    /// Its own ones, and Idex's page and canvas.
    #[default]
    Own,
    /// Not even another one of the same app.
    None,
    Any,
}

/// A kind of inner area.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "kebab-case")]
pub struct AreaKind {
    pub name: String,
    pub title: String,
    pub icon: String,
    pub about: String,
    pub hue: Option<f32>,
    pub panels: Vec<Panel>,
    /// Not in the inner launcher: it is only opened from elsewhere.
    pub hidden: bool,
    /// The narrowest it can be used at.
    pub least: f32,
    /// It goes up to the top of its area, and leaves room for the icons in the corners by itself.
    pub up: bool,
    /// It goes up to its edges, as a canvas does. Others keep a little away from them.
    pub bare: bool,
    /// What is in it is tiled too, as a menu or a page: a tap on Shift runs its command "tiling" instead of showing the
    /// bullets of the window.
    pub tiles: bool,
    /// How large its window is, when it opens in one of its own. Without it, as large as others.
    pub size: Option<[f32; 2]>,
    /// What can be chosen in it, for areas that follow it: "item" for anything that Umodo knows, "file", "doo". The app says
    /// what is chosen with `Cx::chosen`.
    pub gives: Vec<String>,
    /// What it can show of an area that it follows: one of the words that the other gives. The app is told with `App::follow`.
    pub takes: Vec<String>,
    /// It follows an area of its own app beside it without anybody linking the two.
    pub follows: bool,
    /// It shows things that are searched, filtered and looked at in many ways (`umodo_sdk::explore`). The sections, commands and
    /// contexts for that come from the core.
    pub finds: bool,
    /// Those of these commands that its things have no use for: "item-copy", or "rate-" for all that begin so.
    pub lacks: Vec<String>,
}

impl AreaKind {
    pub fn new(name: &str, title: &str, icon: &str, about: &str) -> AreaKind {
        AreaKind { name: name.into(), title: title.into(), icon: icon.into(), about: about.into(), ..Default::default() }
    }
    pub fn panel(mut self, p: Panel) -> Self {
        self.panels.push(p);
        self
    }
    pub fn hidden(mut self) -> Self {
        self.hidden = true;
        self
    }
    pub fn finds(mut self) -> Self {
        self.finds = true;
        self
    }
    pub fn lacks(mut self, commands: &[&str]) -> Self {
        self.lacks = commands.iter().map(|c| c.to_string()).collect();
        self
    }
    pub fn up(mut self) -> Self {
        self.up = true;
        self
    }
    pub fn bare(mut self) -> Self {
        self.bare = true;
        self
    }
    pub fn tiles(mut self) -> Self {
        self.tiles = true;
        self
    }
    pub fn sized(mut self, w: f32, h: f32) -> Self {
        self.size = Some([w, h]);
        self
    }
    pub fn gives(mut self, what: &[&str]) -> Self {
        self.gives.extend(what.iter().map(|s| s.to_string()));
        self
    }
    pub fn takes(mut self, what: &[&str]) -> Self {
        self.takes.extend(what.iter().map(|s| s.to_string()));
        self
    }
    pub fn follows(mut self) -> Self {
        self.follows = true;
        self
    }
    /// Whether it can be linked with other areas at all.
    pub fn links(&self) -> bool {
        !(self.gives.is_empty() && self.takes.is_empty())
    }
}

/// The panel along one edge.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "kebab-case")]
pub struct Panel {
    pub edge: Edge,
    /// From the edge inwards.
    pub divisions: Vec<Division>,
    pub closed: bool,
}

impl Panel {
    pub fn at(edge: Edge) -> Panel {
        Panel { edge, ..Default::default() }
    }
    pub fn with(mut self, d: Division) -> Self {
        self.divisions.push(d);
        self
    }
    pub fn closed(mut self) -> Self {
        self.closed = true;
        self
    }
}

/// How a division shows which sections it has.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Shown {
    /// Small buttons at its top.
    #[default]
    Buttons,
    /// Tabs at its outer side.
    Tabs,
}

/// A part of a panel, along its whole length.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "kebab-case")]
pub struct Division {
    /// Those that show at first.
    pub active: Vec<String>,
    /// Those that are only a button at first.
    pub inactive: Vec<String>,
    /// Those that aren't even that.
    pub hidden: Vec<String>,
    /// How wide it is, or how high at the top and bottom. 0: as its content.
    pub size: f32,
    pub shown: Shown,
    /// It lies over the area instead of taking room from it.
    pub hover: bool,
    /// Its size can't be dragged.
    pub fixed: bool,
    /// It stays when the panel is closed, as a bar with an address does, and has no buttons of its own.
    pub stays: bool,
}

impl Division {
    pub fn new(size: f32, active: &[&str]) -> Division {
        Division { size, active: active.iter().map(|s| s.to_string()).collect(), ..Default::default() }
    }
    pub fn inactive(mut self, all: &[&str]) -> Self {
        self.inactive = all.iter().map(|s| s.to_string()).collect();
        self
    }
    pub fn hidden(mut self, all: &[&str]) -> Self {
        self.hidden = all.iter().map(|s| s.to_string()).collect();
        self
    }
    pub fn tabs(mut self) -> Self {
        self.shown = Shown::Tabs;
        self
    }
    pub fn hover(mut self) -> Self {
        self.hover = true;
        self
    }
    pub fn fixed(mut self) -> Self {
        self.fixed = true;
        self
    }
    /// A bar that is always there, as high as its content.
    pub fn bar(name: &str) -> Division {
        Division { active: vec![name.into()], stays: true, fixed: true, ..Default::default() }
    }
    /// It isn't there until somebody asks for it.
    pub fn off(mut self) -> Self {
        self.inactive.append(&mut self.active);
        self
    }
}

/// What a division holds: a block with a header.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "kebab-case")]
pub struct Section {
    pub name: String,
    pub title: String,
    pub icon: String,
    pub about: String,
    /// It takes all the height that is left, and scrolls by itself.
    pub fills: bool,
    /// Without a header, if it is the only one of its division.
    pub bare: bool,
    /// How much room it wants at the right of its header, for controls of its own.
    pub head: f32,
    /// There can only be one of it.
    pub single: bool,
    /// At the top and at the bottom it is as high as a number of rows of controls, and shows more of them when somebody
    /// makes it higher.
    pub rows: bool,
    /// There can be any number of it, each with what it shows. Those after the first are called "name~2" and so on.
    pub many: bool,
}

impl Section {
    pub fn new(name: &str, title: &str, icon: &str, about: &str) -> Section {
        Section { name: name.into(), title: title.into(), icon: icon.into(), about: about.into(), ..Default::default() }
    }
    pub fn fills(mut self) -> Self {
        self.fills = true;
        self
    }
    pub fn bare(mut self) -> Self {
        self.bare = true;
        self
    }
    pub fn head(mut self, w: f32) -> Self {
        self.head = w;
        self
    }
    pub fn rows(mut self) -> Self {
        self.rows = true;
        self
    }
    pub fn many(mut self) -> Self {
        self.many = true;
        self
    }

    /// What it is called where it is shown: from the second one of its kind on, with its number.
    pub fn title_of(&self, name: &str) -> String {
        match name.split_once('~') { Some((_, n)) => format!("{} {n}", self.title), None => self.title.clone() }
    }
}

/// Something the app can do, from a hotkey, a menu, the command palette or a doo.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "kebab-case")]
pub struct Command {
    pub name: String,
    pub title: String,
    pub icon: String,
    pub about: String,
    /// The hotkeys that run it at first: "Ctrl+N", "F2".
    pub keys: Vec<String>,
    /// Where they do: names of contexts, all of which have to hold.
    pub when: Vec<String>,
    /// The area it is about, if it is only for one kind.
    pub area: String,
    /// The group it is in, in lists.
    pub group: String,
    /// Not in the palette.
    pub quiet: bool,
    /// Its hotkeys work in every program, not only in the app's own areas.
    pub everywhere: bool,
}

impl Command {
    pub fn new(name: &str, title: &str, icon: &str, keys: &[&str]) -> Command {
        Command { name: name.into(), title: title.into(), icon: icon.into(), keys: keys.iter().map(|s| s.to_string()).collect(), ..Default::default() }
    }
    pub fn about(mut self, s: &str) -> Self {
        self.about = s.into();
        self
    }
    pub fn when(mut self, c: &str) -> Self {
        self.when.push(c.into());
        self
    }
    pub fn area(mut self, a: &str) -> Self {
        self.area = a.into();
        self
    }
    pub fn group(mut self, a: &str) -> Self {
        self.group = a.into();
        self
    }
    pub fn quiet(mut self) -> Self {
        self.quiet = true;
        self
    }
    pub fn everywhere(mut self) -> Self {
        self.everywhere = true;
        self
    }
}

/// A state that hotkeys, triggers and menus can ask for: "explorer:over-item".
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "kebab-case")]
pub struct Context {
    pub name: String,
    pub title: String,
    pub about: String,
    /// Only the app itself knows when it holds, and it can do so while nothing of the app is open. As long as a hotkey, a menu or
    /// a trigger uses it, the app runs.
    pub awake: bool,
}

impl Context {
    pub fn new(name: &str, title: &str, about: &str) -> Context {
        Context { name: name.into(), title: title.into(), about: about.into(), awake: false }
    }
    pub fn awake(mut self) -> Context {
        self.awake = true;
        self
    }
}

/// How a setting is set.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SetBy {
    #[default]
    Switch,
    Number { min: f64, max: f64, step: f64, unit: String },
    Choice(Vec<String>),
    Text,
    Color,
    Hotkey,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "kebab-case")]
pub struct Setting {
    pub name: String,
    pub title: String,
    pub about: String,
    pub group: String,
    pub by: SetBy,
    #[serde(with = "crate::json_text")]
    pub usual: Value,
    /// It only counts from the next start of its app on.
    pub restart: bool,
}

impl Setting {
    pub fn new(group: &str, name: &str, title: &str, about: &str, by: SetBy, usual: impl Into<Value>) -> Setting {
        Setting { group: group.into(), name: name.into(), title: title.into(), about: about.into(), by, usual: usual.into(), restart: false }
    }

    /// It only counts from the next start of its app on. Better: mind the change at once.
    pub fn restart(mut self) -> Setting {
        self.restart = true;
        self
    }
}
