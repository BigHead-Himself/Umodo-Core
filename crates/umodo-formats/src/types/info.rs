//! Items and their infos in files: links (`.ulink`), infos beside files (`.jinfo`), saved searches (`.seek`), what a
//! search found (`.got`), and Umodex's own log.

use super::common::{Head, Infos, Link, Target, Things, form, words};
use super::metal::{Part, Tiles};
use super::run::ValueSpec;
use super::work::Ui;
use crate::schema::{Grade, Problem};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

form! {
    /// A link to a file, a folder or a page that is found again after it was moved, on any system.
    LinkFile {
        #[serde(flatten)]
        head: Head,
        #[serde(flatten)]
        to: Target,
        ;
        /// Only to look at: what is opened through this link can't be changed.
        peek: bool,
    }

    /// Infos beside the files that they describe. Named `photo.png.jinfo`, it describes photo.png; named `_.jinfo`, the
    /// folder that it lies in. The infos of what it describes are in `infos`.
    Jinfo {
        #[serde(flatten)]
        head: Head,
        ;
        /// What it describes, if that isn't the file or folder beside it.
        of: Option<Link>,
        /// What kind of item that is: "trip". It is then found with @trip.
        item: Option<String>,
        /// Its item in Umodex, if it already is one.
        id: Option<String>,
        /// More items, that have no files of their own.
        items: Things<Item>,
        /// The same infos for many files at once.
        each: Things<Each>,
        /// What the infos used here are: their types, limits and choices.
        keys: Things<KeyInfo>,
        /// How Explorer shows items of this kind, unless the user chose something else.
        view: Option<View>,
        /// Which infos it shows of them.
        show: Vec<Show>,
    }

    /// An item: something that has infos and can be found.
    Item {
        /// What kind of item it is: "song".
        item: String,
        ;
        title: Option<String>,
        id: Option<String>,
        /// The file, folder or page that it stands for.
        of: Option<Link>,
        infos: Infos,
        tags: Vec<String>,
        /// Its children: items that belong to it.
        items: Things<Item>,
    }

    /// Infos for every file whose path fits.
    Each {
        /// Which files, from the folder of this jinfo: "{artist}/{album} ({year})/{track} - {title}.flac". * is any
        /// text, ** any folders, and a name in { } is any text that can be used below under that name. A / at the end
        /// means folders.
        files: String,
        ;
        /// Files that are left out, written in the same way.
        except: Vec<String>,
        /// What kind of item each is.
        item: Option<String>,
        /// Their names: "{title}". {name}, {stem}, {ext} and {folder} are always there.
        title: Option<String>,
        /// Their infos. Texts can use the names in { }.
        infos: Infos,
        tags: Vec<String>,
        /// The infos of the item that they belong to: {"album": "{album}"} makes an album the parent of its songs.
        parent: Infos,
    }

    /// What an info is: its type, its limits, and how it behaves.
    KeyInfo {
        /// Its key.
        key: String,
        #[serde(flatten)]
        value: ValueSpec,
        ;
        icon: Option<String>,
        /// Other names for the same info.
        also: Vec<String>,
        /// The kinds of items that have it.
        of: Vec<String>,
    }

    /// A saved search. Its parts can be there or not: what is searched, which infos are shown, how, and in which
    /// arrangement of the window. What isn't there stays as it was when the search is opened.
    Seek {
        #[serde(flatten)]
        head: Head,
        ;
        search: Option<Search>,
        /// Which infos are shown of what is found, in this order.
        show: Vec<Show>,
        view: Option<View>,
        /// Explorer's arrangement: its Contents area with its panels and their sections, or the whole app with other areas
        /// beside it.
        ui: Option<Ui>,
        /// The kind of items that it is for, where that isn't in the search: "song". One that only holds infos, or only the view,
        /// is offered for these.
        item: Option<String>,
        /// A word that stands for this search in the search bar.
        word: Option<String>,
        hotkey: Option<String>,
        /// The hotkey is pressed twice, quickly.
        twice: bool,
    }

    /// What is searched.
    Search {
        ;
        /// The search, written as in the search bar: "@song rating:>4 #live".
        find: Option<String>,
        /// Where: folders, drives, "tags", "contexts". Without it, everywhere.
        r#in: Vec<String>,
        /// How many levels below that place are searched: 0 is only what is right there. Without it, everything below it.
        levels: Option<u32>,
        /// Buttons beside the search that narrow it.
        filters: Vec<Filter>,
        /// One of the quick filters that are on is enough. Otherwise all of them have to fit.
        any: bool,
        /// The most results.
        limit: Option<u32>,
    }

    /// A button that narrows a search.
    Filter {
        /// Its name.
        filter: String,
        ;
        /// What it adds to the search.
        find: Option<String>,
        /// Where it goes to.
        r#in: Option<String>,
        icon: Option<String>,
        hotkey: Option<String>,
        /// Switched on.
        on: bool,
    }

    /// How what was found is shown.
    View {
        ;
        r#as: Option<ViewKind>,
        /// How large the pictures are, in points.
        size: Option<f64>,
        /// The info that gives the picture. Without it, the file's own preview.
        picture: Option<String>,
        /// The order: ["rating desc", "title"]. Without "desc", from the smallest up.
        sort: Vec<String>,
        /// Grouped by these infos, the outermost first: ["genre", "date by year"]. "by" puts values together in steps: a
        /// number, a size, "day", "week", "month", "quarter", "year", "15 minutes", "letter".
        group: Vec<String>,
        /// Split by this info into tabs or pages.
        split: Option<String>,
        into: Option<Into>,
        /// The longest text of an info, in letters. Longer ones are cut.
        longest: Option<u32>,
        /// For "tree": the infos that make its levels.
        levels: Vec<String>,
        /// For "tree": a table beside it.
        table: bool,
        /// For "bricks": rows of the same height, instead of columns of the same width.
        rows: bool,
        /// For "custom": what each item looks like.
        custom: Option<Box<Tiles<Part>>>,
        /// For graphs: the info along the bottom.
        x: Option<String>,
        /// For graphs: one info or more upwards.
        y: Vec<String>,
        /// For graphs: the info that decides the color.
        color: Option<String>,
        /// For graphs: the info that decides the size of a bubble, a dot or a tile.
        dot: Option<String>,
        /// For graphs: how several lines, bars or pies stand together.
        together: Option<Together>,
        /// For graphs: each is drawn over its own range, so that all fill the height.
        own_ranges: bool,
        /// For bars and lines: lying down.
        sideways: bool,
        /// The infos named on the graph.
        labels: Vec<String>,
        /// How many things are on a page. Without it, all are below each other.
        page: Option<u32>,
        /// What this kind of view offers besides, as far as it isn't as usual: {"names": false, "columns": 3}.
        options: Map<String, Value>,
    }

    /// The first line of a list of results.
    GotHead {
        #[serde(flatten)]
        head: Head,
        ;
        /// The saved search that was run.
        seek: Option<String>,
        /// The search itself.
        find: Option<String>,
        r#in: Vec<String>,
        /// When.
        time: Option<String>,
        /// How many were found. The file can hold fewer.
        count: Option<u64>,
        /// The infos that each line has, in this order.
        show: Vec<String>,
        /// The order of the lines, as in a saved search: ["rating desc"].
        sort: Vec<String>,
        /// What they were grouped by: ["genre", "date by year"]. What has several values has a line in each group.
        group: Vec<String>,
    }

    /// One result.
    Found {
        ;
        /// The path of a file.
        file: Option<String>,
        /// The path of a folder.
        folder: Option<String>,
        /// Its ID in Umodex, if it is an item.
        id: Option<String>,
        /// What kind of item it is.
        item: Option<String>,
        title: Option<String>,
        /// Which part of the file it is.
        part: Option<String>,
        size: Option<u64>,
        modified: Option<String>,
        infos: Infos,
        tags: Vec<String>,
    }

    /// The first line of a log of Umodex.
    StoreHead {
        #[serde(flatten)]
        head: Head,
        ;
        /// The device that writes this log. No other one ever does.
        device: Option<String>,
    }

    /// One act: what somebody said about an item at a moment. The items are what remains when all the acts of all devices
    /// are put in the order of their times.
    Act {
        /// When, to the microsecond. Never the same twice on a device, and never earlier than what it had already seen.
        time: String,
        ;
        /// The item, by its ID. Only an act that has `moved` doesn't need one.
        item: Option<String>,
        /// Who: "user", "app:curator", "agent:claude", "rule:music", "import:lastfm".
        by: Option<String>,
        /// The item is of this kind from now on.
        r#is: Option<String>,
        /// Replaces the values of these keys.
        set: Infos,
        /// Adds values to these keys.
        add: Infos,
        /// Takes these values away. true takes away all of a key's.
        drop: Infos,
        /// What the item is a file, folder or page of, or that it was found somewhere else.
        of: Option<Target>,
        /// Connects it with other items: {"parent": ["0193…"], "copy-of": ["0193…"]}.
        ties: Map<String, Value>,
        /// Takes connections away.
        unties: Map<String, Value>,
        /// It is deleted. A later act brings it back.
        gone: bool,
        /// It is the same as this other item. Of the two, the older ID counts from now on, for all that was said about either.
        /// "" takes that back.
        same_as: Option<String>,
        /// The act was made in this app, or by this session of an agent.
        r#in: Option<String>,
        /// On this device, a folder has another place now, with everything in it. So one line is enough for thousands of
        /// files.
        moved: Option<Moved>,
    }

    /// From where to where a folder was moved, as whole paths.
    Moved {
        from: String,
        to: String,
        ;
    }
}

words! {
    ViewKind {
        Icons, List, Cards, Tiles, Bricks, Table, Tree, Custom,
        /// Columns of cards, one for each value of the first group. Cards are dragged from one to another.
        Board,
        /// Along a ruler of time, with a lane for each group. `x` is the info where a thing begins, `y` where it ends.
        Lanes,
        /// Rows and columns of colored fields.
        HeatMap,
        Lines, Bars, Bubbles, Treemap, Pie,
        /// Items as dots, with lines between those that belong together.
        Nodes,
    }
    Into { Tabs, Pages }
    Together { SideBySide, Stacked, Overlaid,
        /// Each stack makes up 100 %.
        Shares,
        /// A graph for each.
        Apart,
    }
    InfoLook { Text,
        /// As long as the value is large.
        Bars,
        /// The larger the value, the stronger the color.
        Heat, Progress, Stars, Picture,
        /// A dot in the color of the value.
        Dot,
        /// Only the icon of the value, for those that have one.
        Icon,
    }
    Place { Column,
        /// Right of the item's name.
        Beside,
        /// At the right edge of the item.
        Edge,
        /// In a bar along the bottom of the item.
        Bar,
    }
}

/// An info that is shown: its path ("rating", "p.album.p.artist"), a formula ("=size / length"), or an object that
/// says more.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(untagged)]
pub enum Show {
    Info(String),
    More(Box<ShowMore>),
}

form! {
    /// An info that is shown.
    ShowMore {
        /// Its path or its formula.
        info: String,
        ;
        /// The name to show.
        title: Option<String>,
        /// Where it stands.
        place: Option<Place>,
        /// How wide its column is, in points.
        width: Option<f64>,
        /// The longest text, in letters.
        longest: Option<u32>,
        /// How its values look in a table or a tree, if not as text.
        look: Option<InfoLook>,
    }
}

impl Show {
    pub fn path(&self) -> &str {
        match self {
            Show::Info(s) => s,
            Show::More(m) => &m.info,
        }
    }
}

fn check_search(find: &str, at: String, out: &mut Vec<Problem>) {
    for h in crate::query::parse(find).hints {
        out.push(Problem { grade: Grade::Odd, at: at.clone(), say: h.say });
    }
}

fn check_info(s: &str, at: String, out: &mut Vec<Problem>) {
    if let Err(say) = crate::arrange::What::read(s) {
        out.push(Problem { grade: Grade::Wrong, at, say });
    }
}

fn check_by(s: &str, at: String, out: &mut Vec<Problem>) {
    if let Err(say) = crate::arrange::By::read(s) {
        out.push(Problem { grade: Grade::Wrong, at, say });
    }
}

pub fn check_view(v: &View, at: &str, out: &mut Vec<Problem>) {
    for (i, s) in v.sort.iter().enumerate() {
        check_by(s, format!("{at}/sort/{i}"), out);
    }
    for (i, s) in v.group.iter().enumerate() {
        check_by(s, format!("{at}/group/{i}"), out);
    }
    if let Some(s) = &v.split {
        check_by(s, format!("{at}/split"), out);
    }
    if v.into.is_some() && v.split.is_none() {
        out.push(Problem { grade: Grade::Odd, at: format!("{at}/into"), say: "needs `split`, the info to split by".into() });
    }
    if let Some(c) = &v.custom {
        super::metal::check_metal(c, &format!("{at}/custom"), out);
    }
}

pub fn check_shows(l: &[Show], at: &str, out: &mut Vec<Problem>) {
    for (i, s) in l.iter().enumerate() {
        check_info(s.path(), format!("{at}/{i}"), out);
    }
}

impl Seek {
    pub fn check(&self, out: &mut Vec<Problem>) {
        if let Some(s) = &self.search {
            check_search(s.find.as_deref().unwrap_or(""), "/search/find".into(), out);
            for (i, f) in s.filters.iter().enumerate() {
                check_search(f.find.as_deref().unwrap_or(""), format!("/search/filters/{i}/find"), out);
            }
        }
        check_shows(&self.show, "/show", out);
        if let Some(v) = &self.view {
            check_view(v, "/view", out);
        }
        if let Some(Err(e)) = self.hotkey.as_deref().map(crate::keys::Keys::read) {
            out.push(Problem { grade: Grade::Wrong, at: "/hotkey".into(), say: e });
        }
        if let Some(ui) = &self.ui {
            ui.check("/ui", out);
        }
    }
}

impl Jinfo {
    pub fn check(&self, out: &mut Vec<Problem>) {
        for (i, e) in self.each.each() {
            let at = format!("/each/{i}");
            match crate::pattern::Paths::read(&e.files) {
                Err(say) => out.push(Problem { grade: Grade::Wrong, at: format!("{at}/files"), say }),
                Ok(p) => {
                    let known: Vec<String> = p.names().into_iter().chain(crate::pattern::ALWAYS.iter().map(|s| s.to_string())).collect();
                    let texts = e.infos.0.values().chain(e.parent.0.values()).flat_map(texts).chain(e.title.iter().cloned());
                    for t in texts {
                        for n in crate::pattern::holes(&t).into_iter().filter(|n| !known.contains(n)) {
                            out.push(Problem {
                                grade: Grade::Odd,
                                at: at.clone(),
                                say: format!(
                                    "{{{n}}} isn't named in `files`; there are {}",
                                    known.iter().map(|k| format!("{{{k}}}")).collect::<Vec<_>>().join(", ")
                                ),
                            });
                        }
                    }
                }
            }
            for (j, x) in e.except.iter().enumerate() {
                if let Err(say) = crate::pattern::Paths::read(x) {
                    out.push(Problem { grade: Grade::Wrong, at: format!("{at}/except/{j}"), say });
                }
            }
        }
        if let Some(v) = &self.view {
            check_view(v, "/view", out);
        }
        check_shows(&self.show, "/show", out);
        // Infos are checked against what this file says about their keys.
        for (_, k) in self.keys.each() {
            let Some(v) = self.head.infos.0.get(&k.key) else { continue };
            let all = v.as_array().map_or(std::slice::from_ref(v), |a| a.as_slice());
            if all.len() > 1 && !k.value.many {
                out.push(Problem {
                    grade: Grade::Odd,
                    at: format!("/infos/{}", k.key),
                    say: format!("has {} values, but `keys` doesn't say that {} can have `many`", all.len(), k.key),
                });
            }
            for v in all {
                let n = crate::value::Value::read(v, k.value.r#type).number();
                if let Some(n) = n.filter(|n| k.value.min.is_some_and(|m| *n < m) || k.value.max.is_some_and(|m| *n > m)) {
                    out.push(Problem { grade: Grade::Odd, at: format!("/infos/{}", k.key), say: format!("{n} lies outside of what `keys` allows") });
                }
            }
        }
    }
}

fn texts(v: &Value) -> Vec<String> {
    match v {
        Value::String(s) => vec![s.clone()],
        Value::Array(a) => a.iter().flat_map(texts).collect(),
        Value::Object(m) => m.values().flat_map(texts).collect(),
        _ => vec![],
    }
}
