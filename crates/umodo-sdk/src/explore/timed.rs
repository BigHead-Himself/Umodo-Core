//! Results with a period: what is searched are the things of a stretch of time, which a strip above the results sets.

use super::{Explorer, Explores, Item, Listed, Saved, Shared};
use crate::cx::Cx;
use crate::kit::{Period, Scale};
use crate::parts::kit::strip;
use crate::say::Area;
use crate::ui::Ui;
use jiff::civil::Date;
use serde_json::Value;
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;
use umodo_formats::time::Now;

struct Stretch {
    period: Period,
    list: Shared,
    /// The saved search that is shown.
    seek: Option<String>,
    /// The scale of the saved search that is shown first is taken over: nobody has set another one.
    takes: bool,
    /// It is known what is shown.
    known: bool,
    /// What the list was made for.
    built: Option<(Period, u64)>,
}

/// The areas with results of an app whose things have a time.
pub struct Timed {
    pub ex: Explores,
    made: Rc<RefCell<Vec<Shared>>>,
    all: BTreeMap<Area, Stretch>,
    /// Which scale a saved search is for. It is set when the search is chosen.
    scales: Vec<(&'static str, Scale)>,
    /// Choosing a scale chooses its saved search too.
    pub both: bool,
}

impl Timed {
    /// `list`: an empty list with the kinds and infos that there are. `make`: what shows it.
    pub fn new(kinds: &[&str], scales: Vec<(&'static str, Scale)>, seeks: Vec<Saved>, list: impl Fn() -> Listed + 'static, make: impl Fn(&str, &Shared) -> Explorer + 'static) -> Timed {
        let made: Rc<RefCell<Vec<Shared>>> = Default::default();
        let m = made.clone();
        let ex = Explores::new(kinds, seeks, move |kind| {
            let l: Shared = Rc::new(RefCell::new(list()));
            m.borrow_mut().push(l.clone());
            make(kind, &l)
        });
        Timed { ex, made, all: BTreeMap::new(), scales, both: false }
    }

    fn scale(&self, seek: &str) -> Option<Scale> {
        self.scales.iter().find(|s| s.0 == seek).map(|s| s.1)
    }

    pub fn open(&mut self, cx: &mut Cx, area: Area, kind: &str, state: &Value, today: Date) {
        if !self.ex.open(cx, area, kind) {
            return;
        }
        let Some(list) = self.made.borrow_mut().pop() else { return };
        let was = Period::read(&state["period"]);
        self.all.insert(area, Stretch { period: was.unwrap_or(Period::new(Scale::default(), today)), list, seek: None, takes: was.is_none(), known: false, built: None });
    }

    pub fn close(&mut self, area: Area) {
        self.all.remove(&area);
        self.ex.close(area);
    }

    /// What the app adds to what the area is saved with.
    pub fn save(&self, area: Area) -> Value {
        self.all.get(&area).map_or(Value::Null, |s| serde_json::json!({ "period": s.period.json() }))
    }

    pub fn has(&self, area: Area) -> bool {
        self.all.contains_key(&area)
    }

    pub fn period(&self, area: Area) -> Option<Period> {
        self.all.get(&area).map(|s| s.period)
    }

    /// The area that a command is about.
    pub fn area(&self, a: Option<Area>) -> Option<Area> {
        a.filter(|a| self.has(*a)).or(self.ex.last).or(self.all.keys().next().copied())
    }

    pub fn set_period(&mut self, area: Area, p: Period) {
        let to = self.scales.iter().find(|s| s.1 == p.scale).map(|s| s.0);
        let Some(s) = self.all.get_mut(&area) else { return };
        if s.period == p {
            return;
        }
        let other = s.period.scale != p.scale;
        (s.period, s.takes) = (p, false);
        if self.both && other && let Some(name) = to && s.seek.as_deref() != Some(name) {
            self.ex.show(area, name);
        }
    }

    /// Fills the list if the period or anything in it has changed (`mark`). None: not all of it is there yet, so it is
    /// asked for again.
    pub fn fill(&mut self, area: Area, mark: u64, all: impl FnOnce(Period) -> Option<Vec<Item>>) {
        let (knows, shown) = (self.ex.knows(area), self.ex.shown(area));
        let scale = shown.as_deref().and_then(|s| self.scale(s));
        let Some(s) = self.all.get_mut(&area) else { return };
        if knows && (s.seek != shown || !s.known) {
            if let Some(k) = scale.filter(|_| s.known || s.takes) {
                s.period.scale = k;
            }
            (s.seek, s.known) = (shown, true);
        }
        if s.built != Some((s.period, mark)) {
            let l = all(s.period);
            let whole = l.is_some();
            if let Some(l) = l {
                s.list.borrow_mut().set(l);
            }
            s.built = whole.then_some((s.period, mark));
        }
    }

    /// Asks for all of the list again.
    pub fn again(&mut self) {
        self.all.values_mut().for_each(|s| s.built = None);
    }

    /// The strip that sets the period. `marked`: the days of its calendar that have something.
    pub fn strip(&mut self, ui: &mut Ui, area: Area, scales: &[Scale], now: &Now, marked: &dyn Fn(Date) -> bool, more: impl FnOnce(&mut Ui)) {
        let Some(mut p) = self.period(area) else { return };
        if strip(ui, &mut p, scales, now, marked, more) {
            self.set_period(area, p);
        }
    }
}
