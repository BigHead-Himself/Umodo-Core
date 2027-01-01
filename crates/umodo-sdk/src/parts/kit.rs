//! What the core shows for things that have a time, a goal, an order or a line of text that says them.

use crate::color::Color;
pub use crate::kit::Goal;
use crate::kit::{Period, Scale, Word};
use crate::node::{self, Block, Did};
pub use crate::node::{Cell, Lane, LaneDid, LaneOver, Series, Span, Stay, Top, WeekDid, WeekOver};
use crate::say::{Held, Load};
use crate::ui::{Id, Response, Ui};
use jiff::civil::Date;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use umodo_formats::time::Now;
use umodo_formats::words::day::{add_days, monday};

// ----- spans of time -------------------------------------------------------------------------------------------------

pub struct Lanes<'a> {
    id: String,
    view: &'a mut (f64, f64),
    n: node::Lanes,
    takes: Vec<String>,
}

pub struct LanesShown {
    pub did: Option<LaneDid>,
    /// The keys that were held while it was done.
    pub held: Held,
    pub over: LaneOver,
    /// What the mouse has carried here and let go: the lane, the moment, and what it is.
    pub dropped: Option<(usize, f64, Load)>,
    pub response: Response,
}

impl<'a> Lanes<'a> {
    pub fn new(id: &str, lanes: &[Lane], view: &'a mut (f64, f64), all: (f64, f64)) -> Lanes<'a> {
        let n = node::Lanes { lanes: lanes.to_vec(), view: [view.0, view.1], all: [all.0, all.1], ..Default::default() };
        Lanes { id: id.into(), view, n, takes: vec![] }
    }
    pub fn now(mut self, at: f64) -> Self {
        self.n.now = Some(at);
        self
    }
    pub fn head(mut self, at: f64) -> Self {
        self.n.head = Some(at);
        self
    }
    pub fn chosen(mut self, id: Option<u64>) -> Self {
        self.n.chosen = id;
        self
    }
    pub fn range(mut self, r: Option<(usize, f64, f64)>) -> Self {
        self.n.range = r;
        self
    }
    pub fn left(mut self, w: f32) -> Self {
        self.n.left = Some(w);
        self
    }
    /// Spans can be moved, in steps of `snap`. 0: wherever the mouse is.
    pub fn edit(mut self, snap: f64) -> Self {
        self.n.edit = Some(snap);
        self
    }
    /// Time runs downwards.
    pub fn down(mut self, yes: bool) -> Self {
        self.n.down = yes;
        self
    }
    /// Spans also stop at the ends of others.
    pub fn near(mut self) -> Self {
        self.n.near = true;
        self
    }
    /// Spans that lie over each other share the width of their lane.
    pub fn share(mut self) -> Self {
        self.n.share = true;
        self
    }
    pub fn within(mut self) -> Self {
        self.n.within = true;
        self
    }
    /// Its head is where what plays around it is ([`crate::parts::play::Player::show`]), and what it shows goes on with that.
    pub fn plays(mut self) -> Self {
        self.n.plays = true;
        self
    }
    pub fn hours(mut self) -> Self {
        self.n.hours = true;
        self
    }
    pub fn played(mut self) -> Self {
        self.n.played = true;
        self
    }
    pub fn no_names(mut self) -> Self {
        self.n.no_names = true;
        self
    }
    /// Lanes get a little higher where there is room for it.
    pub fn fills(mut self) -> Self {
        self.n.fills = true;
        self
    }
    pub fn long(mut self, h: f32) -> Self {
        self.n.long = h;
        self
    }
    pub fn least(mut self, w: f32) -> Self {
        self.n.least = w;
        self
    }
    /// Above lanes that go downwards, what takes whole ones. There is room for it even if there is nothing.
    pub fn tops(mut self, l: Vec<Top>) -> Self {
        self.n.tops = Some(l);
        self
    }
    /// What a click on the name of a lane does.
    pub fn name_tip(mut self, s: &str) -> Self {
        self.n.name_tip = s.into();
        self
    }
    /// The mouse can carry loads of these kinds here. `long`: the time that one of them takes.
    pub fn takes(mut self, kinds: &[&str], long: f64) -> Self {
        self.takes = kinds.iter().map(|k| k.to_string()).collect();
        self.n.carried = long;
        self
    }
    pub fn show(self, ui: &mut Ui) -> LanesShown {
        let response = ui.put(&self.id, self.n);
        if let Some(mut n) = response.node() {
            n.takes = self.takes;
        }
        let (mut did, mut dropped, mut held) = (None, None, Held::default());
        let mut over = ui.data(|d| d.get_temp::<LaneOver>(response.id)).unwrap_or_default();
        match response.set::<LanesSaid>() {
            Some(LanesSaid::View(a, b)) => *self.view = (a, b),
            Some(LanesSaid::Did(d, h)) => (did, held) = (Some(d), h),
            Some(LanesSaid::Dropped { lane, at, load }) => dropped = Some((lane, at, load)),
            Some(LanesSaid::Over(o)) => {
                over = o;
                ui.data_mut(|d| d.insert_temp(response.id, o));
            }
            None => (),
        }
        LanesShown { did, held, over, dropped, response }
    }
}

/// What the core says of lanes.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum LanesSaid {
    View(f64, f64),
    /// With the keys that were held.
    Did(LaneDid, Held),
    Over(LaneOver),
    Dropped { lane: usize, at: f64, load: Load },
}

/// A month as weeks that go on without an end.
pub struct Weeks<'a> {
    id: String,
    month: &'a mut Date,
    n: node::Weeks,
}

pub struct WeeksShown {
    pub did: Option<WeekDid>,
    pub over: WeekOver,
    pub response: Response,
}

/// What the core says of weeks.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum WeeksSaid {
    Month(Date),
    Did(WeekDid),
    Over(WeekOver),
}

impl<'a> Weeks<'a> {
    /// `month`: a day of the one in sight. It changes as somebody scrolls. `stays`: everything in [`Weeks::span`], in the order
    /// of its time.
    pub fn new(id: &str, month: &'a mut Date, today: Date, stays: Vec<Stay>) -> Weeks<'a> {
        Weeks { id: id.into(), n: node::Weeks { month: *month, today, stays, ..Default::default() }, month }
    }
    /// The first day that can come in sight before the app is told of another month, and the one after the last.
    pub fn span(month: Date) -> (Date, Date) {
        let first = monday(month.first_of_month());
        (add_days(first, -28), add_days(first, 71))
    }
    pub fn chosen(mut self, id: Option<u64>) -> Self {
        self.n.chosen = id;
        self
    }
    /// The selected day.
    pub fn day(mut self, d: Option<Date>) -> Self {
        self.n.day = d;
        self
    }
    /// The numbers of the weeks.
    pub fn numbers(mut self, yes: bool) -> Self {
        self.n.numbers = yes;
        self
    }
    pub fn show(self, ui: &mut Ui) -> WeeksShown {
        let response = ui.put(&self.id, self.n);
        let mut did = None;
        let mut over = ui.data(|d| d.get_temp::<WeekOver>(response.id)).unwrap_or_default();
        match response.set::<WeeksSaid>() {
            Some(WeeksSaid::Month(m)) => *self.month = m,
            Some(WeeksSaid::Did(d)) => did = Some(d),
            Some(WeeksSaid::Over(o)) => {
                over = o;
                ui.data_mut(|d| d.insert_temp(response.id, o));
            }
            None => (),
        }
        WeeksShown { did, over, response }
    }
}

// ----- graphs --------------------------------------------------------------------------------------------------------

impl Series {
    pub fn new(name: impl Into<String>, color: Color, points: Vec<[f64; 2]>) -> Series {
        Series { name: name.into(), color, points, dots: false }
    }
    pub fn dots(mut self) -> Series {
        self.dots = true;
        self
    }
}

impl node::Graph {
    pub fn new(series: &[Series]) -> node::Graph {
        node::Graph { series: series.to_vec(), ..Default::default() }
    }
    /// A line at a value that is to be reached, or not to be passed.
    pub fn goal(mut self, v: f64, text: impl Into<String>) -> Self {
        self.goals.push((v, text.into()));
        self
    }
    pub fn title(mut self, x: impl Into<String>, y: impl Into<String>) -> Self {
        self.titles = [x.into(), y.into()];
        self
    }
    pub fn show(self, ui: &mut Ui, id: &str) -> Graphed {
        let response = ui.put(id, self);
        let (clicked, range) = match response.set::<GraphSaid>() {
            Some(GraphSaid::Point(a, b)) => (Some((a, b)), None),
            Some(GraphSaid::Range(a, b)) => (None, Some((a, b))),
            None => (None, None),
        };
        Graphed { response, clicked, range }
    }
}

pub struct Graphed {
    pub response: Response,
    /// The series and its point.
    pub clicked: Option<(usize, usize)>,
    /// From where to where somebody dragged along the axis.
    pub range: Option<(f64, f64)>,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum GraphSaid {
    Point(usize, usize),
    Range(f64, f64),
}

/// A field for each column and row. The answer is the one that was clicked.
#[expect(clippy::too_many_arguments)]
pub fn heat(ui: &mut Ui, id: &str, columns: &[String], rows: &[String], value: &dyn Fn(usize, usize) -> Option<f64>, color: Color, cell: f32, say: &dyn Fn(usize, usize, f64) -> (String, String)) -> Option<(usize, usize)> {
    let values: Vec<Vec<Option<f64>>> = (0..columns.len()).map(|c| (0..rows.len()).map(|r| value(c, r)).collect()).collect();
    let says = values.iter().enumerate().map(|(c, l)| l.iter().enumerate().map(|(r, v)| v.map_or_else(Default::default, |v| say(c, r, v))).collect()).collect();
    ui.put(id, node::Heat { columns: columns.to_vec(), rows: rows.to_vec(), values, says, color, cell }).set()
}

// ----- rows to type in -----------------------------------------------------------------------------------------------

impl Cell {
    pub fn new(title: impl Into<String>, wide: f32) -> Cell {
        Cell { title: title.into(), wide, typed: true, ..Default::default() }
    }
    pub fn number(mut self) -> Self {
        self.right = true;
        self
    }
    pub fn says(mut self) -> Self {
        (self.typed, self.right) = (false, true);
        self
    }
    pub fn faint(mut self, s: impl Into<String>) -> Self {
        self.faint = s.into();
        self
    }
}

/// Something that fits what is being typed: its icon, its name, and what stands behind it.
pub type Fits = (String, String, String);

pub struct Rows<'a> {
    pub id: Id,
    pub cells: &'a [Cell],
    /// Below the last row.
    pub total: Option<Vec<String>>,
    /// What fits a text in a column.
    pub fits: &'a dyn Fn(usize, &str) -> Vec<Fits>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
#[non_exhaustive]
pub enum RowDid {
    /// A cell was left with another text: row, column, text. The row behind the last one is a new one.
    Set(usize, usize, String),
    /// One of those that fit was chosen: row, column, its number.
    Fit(usize, usize, usize, String),
    /// A row goes.
    Gone(usize),
    /// This is being typed in a column.
    Types(usize, String),
    /// A row was clicked with this button: "left", "twice", "right" or "middle", or "ctrl" for the left one with Ctrl.
    Row(usize, String),
    /// The mouse is over this row now, or over none.
    Over(Option<usize>),
}

#[derive(Clone)]
struct Typing(usize, String);
#[derive(Clone)]
struct Go(u64, usize, usize);

impl Rows<'_> {
    /// `rows`: the texts of the cells. What somebody types is told when the cell is left.
    pub fn show(self, ui: &mut Ui, rows: &[Vec<String>]) -> Option<RowDid> {
        let id = ui.would_be(("Cells", self.id));
        let mut did = match ui.ctx().did(id.0) {
            Some(Did::Set { to, .. }) => serde_json::from_value(to).ok(),
            _ => None,
        };
        if let Some(RowDid::Types(c, text)) = &did {
            ui.data_mut(|d| d.insert_temp(id, Typing(*c, text.clone())));
            did = None;
        } else if did.is_some() {
            ui.data_mut(|d| d.remove::<Typing>(id));
        }
        let fits = ui.data(|d| d.get_temp::<Typing>(id)).map(|t| (t.0, t.1.clone(), (self.fits)(t.0, &t.1)));
        let go = ui.data(|d| d.get_temp::<Go>(self.id)).map(|g| (g.0, g.1, g.2));
        ui.put(self.id, node::Cells { heads: self.cells.to_vec(), rows: rows.to_vec(), total: self.total, fits, go, finds: true });
        did
    }

    /// The caret goes to a cell.
    pub fn go_to(ui: &Ui, id: Id, row: usize, cell: usize) {
        let n = ui.data(|d| d.get_temp::<Go>(id)).map_or(1, |g| g.0 + 1);
        ui.data_mut(|d| d.insert_temp(id, Go(n, row, cell)));
    }
}

// ----- blocks in an order --------------------------------------------------------------------------------------------

/// What a block says while it is closed.
#[derive(Default)]
pub struct Head {
    pub icon: String,
    pub title: String,
    /// At its end.
    pub right: String,
    pub hue: Option<f32>,
}

/// What was done with a stack.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum StackDid {
    Gone(usize),
    Twice(usize),
    /// From one place to another.
    To(usize, usize),
    Copy(usize),
    On(usize, bool),
    Open(usize, bool),
    Add,
    Paste,
}

#[derive(Clone, Default)]
struct Opens(Vec<usize>);

/// Opens one of the blocks of a stack that is put here next.
pub fn open_block(ui: &Ui, id: &str, n: usize) {
    let key = ui.would_be(("Stack", id));
    ui.data_mut(|d| {
        let l = &mut d.get_temp_mut_or_default::<Opens>(key).0;
        if !l.contains(&n) {
            l.push(n);
        }
    });
}

/// `what`: how one of them is called, "rule". `on`: whether it counts. `body`: its values, one per row; true if one has
/// changed. The answer: something has changed.
#[expect(clippy::too_many_arguments)]
pub fn stack<T: Clone + Serialize + DeserializeOwned>(ui: &mut Ui, id: &str, l: &mut Vec<T>, what: &str, on: impl Fn(&mut T) -> &mut bool, head: impl Fn(&T) -> Head, mut body: impl FnMut(&mut Ui, usize, &mut T) -> bool, new: impl Fn() -> T) -> bool {
    let key = ui.would_be(("Stack", id));
    let mut open = ui.data(|d| d.get_temp::<Opens>(key)).unwrap_or_default().0;
    let copied = Id::new(("stack-copied", what));
    let did = match ui.ctx().did(key.0) {
        Some(Did::Set { to, .. }) => serde_json::from_value::<StackDid>(to).ok(),
        _ => None,
    };
    let mut changed = true;
    match did {
        Some(StackDid::Gone(n)) if n < l.len() => {
            l.remove(n);
            open = open.iter().filter(|o| **o != n).map(|o| o - usize::from(*o > n)).collect();
        }
        Some(StackDid::Twice(n)) if n < l.len() => {
            l.insert(n + 1, l[n].clone());
            open.iter_mut().filter(|o| **o > n).for_each(|o| *o += 1);
        }
        Some(StackDid::To(a, b)) if a < l.len() => {
            let b = b.min(l.len() - 1);
            let x = l.remove(a);
            l.insert(b, x);
            open.iter_mut().for_each(|o| *o = if *o == a { b } else { let o = *o - usize::from(*o > a); o + usize::from(o >= b) });
        }
        Some(StackDid::On(n, yes)) if n < l.len() => *on(&mut l[n]) = yes,
        Some(StackDid::Add) => {
            l.push(new());
            open.push(l.len() - 1);
        }
        Some(StackDid::Paste) => match ui.data(|d| d.get_temp::<Value>(copied)).and_then(|v| serde_json::from_value(v).ok()) {
            Some(x) => l.push(x),
            None => changed = false,
        },
        other => {
            changed = false;
            match other {
                Some(StackDid::Open(n, true)) => open.push(n),
                Some(StackDid::Open(n, false)) => open.retain(|o| *o != n),
                Some(StackDid::Copy(n)) if n < l.len() => {
                    let v = serde_json::to_value(&l[n]).unwrap_or_default();
                    ui.data_mut(|d| d.insert_temp(copied, v));
                }
                _ => (),
            }
        }
    }
    ui.data_mut(|d| d.insert_temp(key, Opens(open.clone())));
    let all = l.iter_mut().map(|x| { let (on, h) = (*on(x), head(x)); Block { icon: h.icon, title: h.title, right: h.right, hue: h.hue, on } }).collect();
    let paste = ui.data(|d| d.get_temp::<Value>(copied)).is_some_and(|v| serde_json::from_value::<T>(v).is_ok());
    ui.hold(id, node::Stack { what: what.into(), all, paste }, |ui| {
        for (n, x) in l.iter_mut().enumerate() {
            if open.contains(&n) {
                changed |= ui.hold(n, node::Group::default().how("open"), |ui| body(ui, n, x)).inner;
            } else {
                ui.put(n, node::Group::default());
            }
        }
    });
    changed
}

// ----- a stretch of time ---------------------------------------------------------------------------------------------

/// Today, back, on, the period in sight with a calendar, and the scales. True: something has changed.
pub fn strip(ui: &mut Ui, p: &mut Period, scales: &[Scale], now: &Now, marked: &dyn Fn(Date) -> bool, more: impl FnOnce(&mut Ui)) -> bool {
    // The days that can be seen in its calendar soon.
    let marked = (-70..=70).map(|n| add_days(p.day, n)).filter(|d| marked(*d)).map(|d| d.to_string()).collect();
    let today = now.local().date();
    let n = node::Period { now: p.json(), scales: scales.iter().map(|s| s.name().to_string()).collect(), today: today.to_string(), marked };
    let r = ui.hold("strip", n, more).response;
    let Some(new) = r.set::<Value>().and_then(|v| Period::read(&v)) else { return false };
    std::mem::replace(p, new) != new
}

/// Bars in as many columns as there is room for; circles where there is little. The answer is the goal that was clicked.
pub fn goal_bars(ui: &mut Ui, all: &[Goal]) -> Option<usize> {
    ui.put("goals", node::Goals { all: all.to_vec() }).set()
}

// ----- a line that says it -------------------------------------------------------------------------------------------

#[derive(Default)]
pub struct Quick {
    pub text: String,
    /// The caret goes there with the next picture.
    pub focus: bool,
}

pub enum Added {
    /// What was typed.
    Text(String),
    /// One of those before.
    Again(usize),
}

impl Quick {
    /// The field, with what was understood of it below, and things that were added before.
    pub fn show(&mut self, ui: &mut Ui, id: &str, example: &str, words: &[Word], before: &[(String, String)]) -> Option<Added> {
        let key = ui.would_be(("Quick", id));
        let mut out = None;
        match ui.ctx().did(key.0) {
            Some(Did::Set { to: Value::String(s), .. }) => self.text = s,
            Some(Did::Set { to, .. }) => out = to.as_u64().map(|n| Added::Again(n as usize)),
            Some(Did::Entered) if !self.text.trim().is_empty() => {
                out = Some(Added::Text(std::mem::take(&mut self.text)));
                self.focus = true;
            }
            Some(Did::Focus { on: true }) => self.focus = false,
            _ => (),
        }
        ui.put(id, node::Quick { text: self.text.clone(), example: example.into(), words: words.to_vec(), before: before.to_vec(), focus: self.focus });
        out
    }
}
