//! What each view offers besides: the options, told as data. The View Selector draws them, the views ask for them.

use crate::explorer::{Did, Explorer};
use crate::item::{InfoKind, Shown};
use serde_json::{Value as Json, json};
use umodo_formats::types::info::{Together, View, ViewKind};

/// Which infos fit.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Fits {
    Any,
    Time,
    /// A time, or how long something takes.
    End,
    /// What can be counted or added up.
    Sum,
}

impl Fits {
    pub fn fits(self, k: &InfoKind) -> bool {
        match self {
            Fits::Any => true,
            Fits::Time => k.shown == Shown::Time,
            Fits::End => matches!(k.shown, Shown::Time | Shown::Duration),
            Fits::Sum => matches!(k.shown, Shown::Number(_) | Shown::Size | Shown::Stars | Shown::Duration | Shown::Progress),
        }
    }
}

/// How an option is set.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Way {
    /// On or off, and what it is as usual.
    Switch(bool),
    /// One of these: what is saved, its icon and its name. The first one is as usual.
    Choice(&'static [(&'static str, &'static str, &'static str)]),
    /// From, to, in steps, and what it is as usual. The last says what one number stands for, instead of being one.
    Number(f64, f64, f64, f64, Option<(f64, &'static str)>),
    /// Any number, or none: that is called so.
    Value(&'static str),
    /// A few words. Without them, it says this.
    Text(&'static str),
    /// An info, or none: that is called so.
    Info(Fits, &'static str),
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Opt {
    pub name: &'static str,
    pub icon: &'static str,
    pub title: &'static str,
    pub tip: &'static str,
    pub way: Way,
    /// Always in sight. The others are in the menu "More".
    pub first: bool,
}

const fn opt(name: &'static str, icon: &'static str, title: &'static str, tip: &'static str, way: Way) -> Opt {
    Opt { name, icon, title, tip, way, first: false }
}

const fn main(name: &'static str, icon: &'static str, title: &'static str, tip: &'static str, way: Way) -> Opt {
    Opt { name, icon, title, tip, way, first: true }
}

/// What a sum is made of where one mark stands for several things.
pub(crate) const SUMS: &[(&str, &str, &str)] = &[("sum", "sigma", "Sum"), ("count", "hash", "How many"), ("average", "divide", "Average"), ("median", "align-center-horizontal", "Median"), ("lowest", "arrow-down-to-line", "Lowest"), ("highest", "arrow-up-to-line", "Highest")];

const PICTURE: Opt = main("picture", "scan", "Picture", "Whether all of a picture is seen, or it fills the card", Way::Choice(&[("whole", "scan", "Whole"), ("cut", "crop", "Fills the card")]));
const NAMES: Opt = main("names", "case-sensitive", "Names of infos", "The name of each info stands before its value", Way::Switch(false));
const TINT: Opt = main("color", "droplet", "Color", "The info that colors each of them", Way::Info(Fits::Any, "None"));

const LONGEST: Opt = opt("longest", "text-cursor-input", "Longest text", "So many characters of an info are shown before it is cut", Way::Number(0.0, 400.0, 10.0, 0.0, Some((0.0, "As many as fit"))));
const PAGES: Opt = opt("page", "file-stack", "Items per page", "Pages to turn, instead of one list to scroll", Way::Number(0.0, 1000.0, 10.0, 0.0, Some((0.0, "All"))));

/// All options of a view, the main ones first.
pub(crate) fn of(kind: &ViewKind, v: &View) -> Vec<Opt> {
    use Way::*;
    let sum = |o: Opt| Opt { first: true, ..o };
    let by = sum(opt("sum", "sigma", "Sum up by", "What a mark shows that stands for several things", Choice(SUMS)));
    let values = opt("values", "hash", "Values", "The numbers are written on it", Switch(false));
    let below = opt("below", "table-2", "Table below", "The same things as a table below it. What is selected in one is selected in the other", Switch(false));
    let zero = opt("zero", "arrow-down-to-line", "Start at zero", "The axis begins at zero, not at the lowest value", Switch(true));
    let log = opt("log", "chart-no-axes-column-increasing", "Logarithmic", "Each step up is ten times as much, for values that are very different", Switch(false));
    let goal = opt("line", "minus", "Line at", "A line across at this value, such as a goal", Value("None"));
    let mean = opt("mean", "divide", "Line at the average", "A line across at the average of all values", Switch(false));
    let called = opt("called", "text-cursor", "Its name", "What stands beside that line", Text("Goal"));
    let per = opt("per", "calendar-days", "One for each", "How much time one of them stands for", Choice(&[("auto", "wand-sparkles", "Auto"), ("hour", "clock", "Hour"), ("day", "calendar", "Day"), ("week", "calendar-range", "Week"), ("month", "calendar-days", "Month"), ("quarter", "calendar-fold", "Quarter"), ("year", "calendar-1", "Year")]));
    let ranges = opt("ranges", "git-compare", "Ranges", "Values that can't be compared can each have a range of their own", Choice(&[("shared", "equal", "Shared axis"), ("normal", "chevrons-up-down", "Normalized"), ("own", "git-fork", "Own axes")]));
    match kind {
        ViewKind::Icons => vec![
            main("picture", "image", "Pictures", "What stands for each thing", Choice(&[("thumbnail", "image", "Thumbnails"), ("icon", "file", "Icons")])),
            main("names", "case-sensitive", "Names", "Their names stand below them", Switch(true)),
        ],
        ViewKind::List => vec![main("columns", "columns-3", "Columns", "As many names as possible need several columns", Choice(&[("one", "rows-3", "One column"), ("across", "arrow-right", "Across first"), ("down", "arrow-down", "Down first")]))],
        ViewKind::Cards | ViewKind::Tiles => vec![PICTURE, NAMES, TINT],
        ViewKind::Bricks => {
            let way = main("rows", "brick-wall", "Bricks", "All of the same width, or all of the same height", Choice(&[("columns", "columns-3", "Same width"), ("rows", "rows-3", "Same height")]));
            if v.rows {
                vec![way, main("infos", "info", "Infos", "Where the infos are", Choice(&[("beside", "panel-right", "Beside the picture"), ("over", "layers", "Over it, below the mouse"), ("none", "eye-off", "None")])), NAMES]
            } else {
                vec![way, main("columns", "columns-3", "Columns", "How many columns there are", Number(0.0, 12.0, 1.0, 0.0, Some((0.0, "As many as fit")))), NAMES, TINT]
            }
        }
        ViewKind::Tree => vec![
            main("open", "list-tree", "Open levels", "How many levels are open at first", Number(0.0, 10.0, 1.0, 0.0, Some((10.0, "All")))),
            main("table", "table-2", "Columns", "The infos stand in columns", Switch(false)),
            opt("lines", "git-fork", "Lines", "Lines from each folder to what is in it", Switch(true)),
            opt("single", "file", "Things without others in them", "Whether folders come first, or what has nothing in it", Choice(&[("last", "arrow-down", "Last"), ("first", "arrow-up", "First")])),
        ],
        ViewKind::Board => vec![
            main("order", "arrow-down-wide-narrow", "Columns", "In which order the columns are", Choice(&[("usual", "list-ordered", "Usual order"), ("most", "arrow-down-wide-narrow", "Fullest first"), ("name", "arrow-down-a-z", "By name")])),
            main("empty", "square-dashed", "Empty columns", "Columns with nothing in them are there too", Switch(true)),
            main("most", "gauge", "Most in a column", "A column with more than that turns red", Number(0.0, 100.0, 1.0, 0.0, Some((0.0, "Any number")))),
        ],
        ViewKind::Lanes => vec![
            main("x", "arrow-right-from-line", "Start", "The info that says when a thing begins", Info(Fits::Time, "Auto")),
            main("y", "arrow-right-to-line", "End", "The info that says when it ends, or how long it takes", Info(Fits::End, "Auto")),
            main("color", "droplet", "Color", "The info that decides the color", Info(Fits::Any, "Auto")),
            opt("way", "move-horizontal", "Direction", "Whether time runs sideways or downwards", Choice(&[("auto", "wand-sparkles", "Auto"), ("sideways", "move-horizontal", "Sideways"), ("down", "move-vertical", "Downwards")])),
            opt("free", "coffee", "Free time", "The time between them is marked", Switch(false)),
        ],
        ViewKind::HeatMap => vec![
            main("x", "arrow-right", "Columns", "What the columns stand for. With a time, each day is a field, as on a calendar", Info(Fits::Any, "Auto")),
            main("color", "arrow-down", "Rows", "What the rows stand for", Info(Fits::Any, "Auto")),
            main("y", "droplet", "Value", "What makes the color of a field strong", Info(Fits::Sum, "How many")),
            by,
            opt("colors", "contrast", "Colors", "One color from faint to strong, or two around a middle value", Choice(&[("one", "droplet", "One color"), ("two", "contrast", "Two colors")])),
            opt("middle", "equal", "Middle value", "Where the two colors meet", Value("The average")),
            opt("steps", "palette", "In 5 steps", "Five colors instead of all between", Switch(false)),
            values,
        ],
        ViewKind::Lines => vec![
            main("x", "arrow-right", "Along X", "What runs along the bottom", Info(Fits::Any, "Auto")),
            main("y", "arrow-up", "Up Y", "What is counted or added up. Several are a line each", Info(Fits::Sum, "How many")),
            main("color", "droplet", "Color", "A line for each value of this info", Info(Fits::Any, "None")),
            by,
            per,
            opt("form", "spline", "Lines", "How they go from one point to the next", Choice(&[("straight", "slash", "Straight"), ("smooth", "spline", "Smooth"), ("steps", "chart-no-axes-column-increasing", "In steps")])),
            opt("points", "circle-dot", "Points", "A dot for each value", Choice(&[("few", "wand-sparkles", "If there are few"), ("on", "circle-dot", "Always"), ("off", "eye-off", "Never")])),
            opt("gaps", "unlink", "Gaps stay open", "Days without a value aren't joined", Switch(false)),
            opt("smooth", "audio-waveform", "Average of the last", "Each point is the average of so many before it", Number(1.0, 60.0, 1.0, 1.0, Some((1.0, "One")))),
            opt("together", "chart-area", "On top of each other", "The lines add up, with an area below each", Switch(false)),
            ranges,
            values,
            below,
            zero,
            log,
            goal,
            called,
            mean,
        ],
        ViewKind::Bars => vec![
            main("x", "arrow-right", "Along X", "What each bar stands for", Info(Fits::Any, "Auto")),
            main("y", "arrow-up", "Up Y", "What is counted or added up. Several are a bar each", Info(Fits::Sum, "How many")),
            main("color", "droplet", "Color", "The bars are divided by this info", Info(Fits::Any, "None")),
            by,
            per,
            opt("together", "chart-column-stacked", "Several values", "How the bars of several values stand", Choice(&[("auto", "wand-sparkles", "Auto"), ("pile", "chart-column-stacked", "Stacked"), ("side", "chart-column", "Side by side"), ("shares", "percent", "Stacked to 100 %")])),
            opt("most", "minimize", "Most bars", "The others are summed up in a last bar, \"Other\"", Number(0.0, 60.0, 1.0, 0.0, Some((0.0, "All")))),
            ranges,
            values,
            below,
            zero,
            log,
            goal,
            called,
            mean,
        ],
        ViewKind::Bubbles => vec![
            main("x", "arrow-right", "Along X", "What runs along the bottom", Info(Fits::Any, "Auto")),
            main("y", "arrow-up", "Up Y", "What runs upwards", Info(Fits::Sum, "Auto")),
            main("color", "droplet", "Color", "What decides the color", Info(Fits::Any, "Auto")),
            main("dot", "circle-dot", "Size", "What decides how large they are", Info(Fits::Sum, "All the same")),
            opt("names", "case-sensitive", "Names", "Whose names stand beside them", Choice(&[("fit", "maximize", "All that fit"), ("chosen", "square-check", "Selected ones"), ("off", "eye-off", "None")])),
            opt("trend", "trending-up", "Line through the middle", "It shows how the two go together", Switch(false)),
            opt("small", "dot", "Smallest", "How large the smallest one is", Number(1.0, 20.0, 1.0, 3.0, None)),
            opt("large", "circle", "Largest", "How large the largest one is", Number(6.0, 90.0, 2.0, 0.0, Some((0.0, "Auto")))),
            below,
            log,
        ],
        ViewKind::Treemap => vec![
            main("y", "expand", "Area", "What makes a rectangle large", Info(Fits::Sum, "How many")),
            main("color", "droplet", "Color", "What decides the color. Without one, each group has its own", Info(Fits::Any, "Auto")),
            by,
            opt("depth", "layers", "Levels in sight", "How many levels of groups are seen at once", Number(1.0, 6.0, 1.0, 6.0, Some((6.0, "All")))),
            opt("least", "case-sensitive", "Smallest with a name", "Rectangles that are less wide have none", Number(10.0, 200.0, 5.0, 25.0, None)),
            opt("other", "minimize", "Small ones together", "What is less than this part of all is summed up as \"Other\", in percent", Number(0.0, 10.0, 0.5, 0.0, Some((0.0, "No")))),
            below,
        ],
        ViewKind::Pie => vec![
            main("y", "chart-pie", "Slices", "What makes a slice large", Info(Fits::Sum, "How many")),
            main("color", "shapes", "Parts", "What each slice stands for, if there are no groups", Info(Fits::Any, "Auto")),
            by,
            opt("hole", "circle", "Hole", "A hole in the middle, with the total in it", Switch(true)),
            opt("show", "percent", "Written on it", "What stands beside each name", Choice(&[("percent", "percent", "Percentages"), ("values", "hash", "Values")])),
            opt("most", "minimize", "Most slices", "The others are summed up as \"Other\"", Number(0.0, 40.0, 1.0, 0.0, Some((0.0, "All")))),
            below,
        ],
        ViewKind::Nodes => vec![
            main("color", "droplet", "Color", "What decides the color", Info(Fits::Any, "Auto")),
            main("dot", "circle-dot", "Size", "What decides how large they are", Info(Fits::Sum, "Links")),
            main("around", "locate-fixed", "Around the active one", "Only what is up to so many links away from it", Number(0.0, 6.0, 1.0, 0.0, Some((0.0, "All things")))),
            opt("parents", "arrow-up-right", "Parents and children", "Links from what holds something to what is in it", Switch(true)),
            opt("siblings", "equal", "Siblings", "Links between things with the same parent", Switch(true)),
            opt("others", "link", "Other links", "All other links", Switch(true)),
            opt("alone", "circle-dashed", "Without links too", "Things that nothing is linked with are there too", Switch(true)),
            opt("push", "expand", "Push", "How strongly they push each other away", Number(0.2, 4.0, 0.2, 1.0, None)),
            below,
        ],
        ViewKind::Table | ViewKind::Custom => vec![
            main("totals", "sigma", "Totals", "A row below the last one with the sum, the average and so on of each column", Switch(false)),
            opt("lines", "align-justify", "Lines", "Lines between the rows", Switch(false)),
            opt("wrap", "text-wrap", "Whole texts", "Long texts go on in the next line instead of being cut", Switch(false)),
            opt("freeze", "pin", "First column stays", "The names stay in sight while the other columns scroll", Switch(true)),
        ],
    }
}

/// The options of the view that is shown, to be asked for.
pub(crate) struct Opts {
    v: View,
    k: ViewKind,
}

impl Opts {
    pub fn new(v: View, k: ViewKind) -> Opts {
        Opts { v, k }
    }

    /// What is saved, if it isn't as usual. Some have a place of their own in the format.
    pub fn raw(&self, name: &str) -> Option<Json> {
        let v = &self.v;
        let on = |b: bool| b.then_some(json!(true));
        match name {
            "x" => v.x.clone().map(|s| json!(s)),
            "y" => v.y.first().map(|s| json!(s)),
            "color" => v.color.clone().map(|s| json!(s)),
            "dot" => v.dot.clone().map(|s| json!(s)),
            "longest" => v.longest.map(|n| json!(n)),
            "page" => v.page.map(|n| json!(n)),
            "table" => on(v.table),
            "rows" => v.rows.then_some(json!("rows")),
            "together" => match (&self.k, &v.together) {
                (ViewKind::Bars, Some(Together::Stacked)) => Some(json!("pile")),
                (ViewKind::Bars, Some(Together::SideBySide)) => Some(json!("side")),
                (ViewKind::Bars, Some(Together::Shares)) => Some(json!("shares")),
                (ViewKind::Bars, _) => None,
                (_, t) => on(*t == Some(Together::Stacked)),
            },
            "ranges" if !v.options.contains_key("ranges") => v.own_ranges.then_some(json!("normal")),
            // Several views can have the same option with another meaning.
            n => v.options.get(&self.key(n)).or(v.options.get(n)).cloned(),
        }
    }

    fn key(&self, name: &str) -> String {
        key(&self.k, name)
    }

    fn way(&self, name: &str) -> Option<Way> {
        of(&self.k, &self.v).into_iter().find(|o| o.name == name).map(|o| o.way)
    }

    pub fn on(&self, name: &str) -> bool {
        self.raw(name).and_then(|j| j.as_bool()).unwrap_or(matches!(self.way(name), Some(Way::Switch(true))))
    }

    pub fn num(&self, name: &str) -> f64 {
        self.raw(name).and_then(|j| j.as_f64()).unwrap_or(match self.way(name) { Some(Way::Number(_, _, _, usual, _)) => usual, _ => 0.0 })
    }

    /// A number that somebody has set, or nothing.
    pub fn value(&self, name: &str) -> Option<f64> {
        self.raw(name).and_then(|j| j.as_f64())
    }

    pub fn word(&self, name: &str) -> String {
        let l = match self.way(name) { Some(Way::Choice(l)) => l, _ => &[] };
        self.raw(name).and_then(|j| j.as_str().map(String::from)).filter(|s| l.iter().any(|x| x.0 == s)).unwrap_or_else(|| l.first().map_or(String::new(), |x| x.0.into()))
    }

    pub fn is(&self, name: &str, word: &str) -> bool {
        self.word(name) == word
    }

    pub fn info(&self, name: &str) -> Option<String> {
        self.raw(name).and_then(|j| j.as_str().map(String::from)).filter(|s| !s.is_empty())
    }

    /// Whether it is as usual.
    pub fn is_usual(&self, o: &Opt) -> bool {
        self.raw(o.name).is_none_or(|j| is_usual(&o.way, &j))
    }
}

fn is_usual(w: &Way, j: &Json) -> bool {
    match w {
        Way::Switch(b) => *j == json!(b),
        Way::Choice(l) => l.first().is_some_and(|x| *j == json!(x.0)),
        Way::Number(_, _, _, n, _) => j.as_f64() == Some(*n),
        Way::Value(_) | Way::Text(_) | Way::Info(..) => j.is_null() || *j == json!("") || *j == json!([]),
    }
}

/// Names that mean something else in each view.
fn key(k: &ViewKind, name: &str) -> String {
    if matches!(name, "names" | "picture" | "columns" | "lines" | "most" | "order" | "values") { format!("{}-{name}", umodo_formats::json::line(&json!(k)).trim_matches('"')) } else { name.into() }
}

impl Explorer {
    pub(crate) fn opts(&self) -> Opts {
        Opts::new(self.view(), self.kind_of_view())
    }

    /// The options that do something as the view is now. The others aren't offered.
    pub(crate) fn options(&self) -> Vec<Opt> {
        if self.custom.is_some() {
            return vec![];
        }
        let (kind, v, o) = (self.kind_of_view(), self.view(), self.opts());
        let time = |n: &str| self.source.infos(&self.ask.kind).iter().any(|k| k.name == n && k.shown == Shown::Time);
        let days = matches!(kind, ViewKind::Lines | ViewKind::Bars | ViewKind::HeatMap) && time(&self.chart_axes(&kind).0);
        let several = v.y.len() > 1 && v.color.is_none();
        let shared = !several || o.is("ranges", "shared");
        let piled = o.on("together") || matches!(o.word("together").as_str(), "pile" | "shares");
        let mut l = of(&kind, &v);
        if !crate::views::is_graph(&kind) && !matches!(kind, ViewKind::Lanes) {
            l.push(LONGEST);
            if v.group.is_empty() && !matches!(kind, ViewKind::Tree | ViewKind::Board) {
                l.push(PAGES);
            }
        }
        l.retain(|x| match (x.name, &kind) {
            ("sum", _) => v.y.iter().any(|y| y != "count"),
            ("per" | "gaps", _) => days,
            ("color", ViewKind::HeatMap) => !days,
            ("color", ViewKind::Pie) => v.group.is_empty(),
            ("ranges", _) => several && !piled,
            ("together", _) => several || v.color.is_some(),
            ("middle", _) => o.is("colors", "two"),
            ("line" | "mean", _) => shared || piled,
            ("called", _) => o.value("line").is_some() && (shared || piled),
            ("zero", _) => !o.on("log"),
            ("log", ViewKind::Lines | ViewKind::Bars) => !piled,
            ("small" | "large", _) => v.dot.is_some(),
            ("depth", _) => !v.group.is_empty(),
            ("others", _) => true,
            _ => true,
        });
        l
    }

    /// Sets an option of the view that is shown. Null: as usual.
    pub(crate) fn set_option(&mut self, name: &str, j: Json) {
        let kind = self.kind_of_view();
        let usual = of(&kind, &self.view()).iter().find(|o| o.name == name).is_none_or(|o| is_usual(&o.way, &j));
        let text = || j.as_str().filter(|s| !s.is_empty()).map(String::from);
        let v = self.view_mut();
        match name {
            "x" => v.x = text(),
            "y" => {
                let l: Vec<String> = match &j { Json::Array(a) => a.iter().filter_map(|x| x.as_str().map(String::from)).collect(), _ => text().into_iter().collect() };
                v.y = l;
            }
            "color" => v.color = text(),
            "dot" => v.dot = text(),
            "longest" => v.longest = j.as_f64().map(|n| n as u32).filter(|n| *n > 0),
            "page" => v.page = j.as_f64().map(|n| n as u32).filter(|n| *n > 0),
            "table" => v.table = j == json!(true),
            "rows" => v.rows = j == json!("rows"),
            "together" => v.together = match j.as_str() { Some("pile") => Some(Together::Stacked), Some("side") => Some(Together::SideBySide), Some("shares") => Some(Together::Shares), _ => (j == json!(true)).then_some(Together::Stacked) },
            n => {
                v.own_ranges &= n != "ranges";
                v.options.remove(n);
                if usual { v.options.remove(&key(&kind, n)); } else { v.options.insert(key(&kind, n), j); }
            }
        }
        self.reveal = true;
        self.did.push(Did::Changed);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_what_is_unusual_is_saved() {
        let mut o = Opts::new(View::default(), ViewKind::Icons);
        assert!(o.on("names") && o.is("picture", "thumbnail"));
        o.v.options.insert("icons-names".into(), json!(false));
        assert!(!o.on("names"));
        // The same name says something else for cards.
        assert!(!Opts::new(o.v.clone(), ViewKind::Cards).on("names"));
        o.v.options.insert("cards-names".into(), json!(true));
        assert!(Opts::new(o.v.clone(), ViewKind::Cards).on("names") && !o.on("names"));
        for k in crate::views::ALL {
            for o in of(&k.0, &View::default()) {
                let name = key(&k.0, o.name);
                assert!(!name.contains(['"', ' ']), "{name}");
            }
        }
    }
}
