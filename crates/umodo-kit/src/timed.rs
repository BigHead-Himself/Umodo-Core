//! Explore with a period: what is searched are the things of a stretch of time, which a strip above the results sets.

use crate::period::{Period, Scale, strip};
use egui::Ui;
use jiff::civil::Date;
use serde_json::Value;
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;
use umodo_explore::{Explorer, Explores, Item, Listed, Pictures, Shared, Shelf};
use umodo_formats::time::Now;
use umodo_host::{Area, Cx};

struct Sight {
    period: Period,
    list: Shared,
    /// The saved search that is shown.
    seek: Option<String>,
    /// What the list was made for.
    built: Option<(Period, u64)>,
}

/// The areas with results of an app whose things have a time.
pub struct Timed {
    pub ex: Explores,
    made: Rc<RefCell<Vec<Shared>>>,
    sights: BTreeMap<Area, Sight>,
    /// Which scale a saved search is for. It is set when the search is chosen.
    scales: Vec<(&'static str, Scale)>,
    /// Choosing a scale chooses its saved search too.
    pub both: bool,
}

impl Timed {
    /// `list`: an empty list with the kinds and infos that there are. `make`: what shows it.
    pub fn new(kinds: &[&str], scales: Vec<(&'static str, Scale)>, list: impl Fn() -> Listed + 'static, make: impl Fn(&str, Shared, Rc<RefCell<Shelf>>, Rc<RefCell<Pictures>>) -> Explorer + 'static) -> Timed {
        let made: Rc<RefCell<Vec<Shared>>> = Default::default();
        let m = made.clone();
        let ex = Explores::new(kinds, move |kind, shelf, pics| {
            let l: Shared = Rc::new(RefCell::new(list()));
            m.borrow_mut().push(l.clone());
            make(kind, l, shelf, pics)
        });
        Timed { ex, made, sights: BTreeMap::new(), scales, both: false }
    }

    fn scale(&self, seek: &str) -> Option<Scale> {
        self.scales.iter().find(|s| s.0 == seek).map(|s| s.1)
    }

    pub fn open(&mut self, area: Area, kind: &str, state: &Value, today: Date) {
        self.ex.open(area, kind, state);
        let Some(list) = self.made.borrow_mut().pop() else { return };
        let seek = self.ex.get(area).and_then(|e| e.shown());
        let period = Period::read(&state["period"]).unwrap_or(Period::new(seek.as_deref().and_then(|s| self.scale(s)).unwrap_or_default(), today));
        self.sights.insert(area, Sight { period, list, seek, built: None });
    }

    pub fn close(&mut self, area: Area) {
        self.ex.close(area);
        self.sights.remove(&area);
    }

    pub fn save(&self, area: Area) -> Value {
        let mut v = self.ex.save(area);
        if let (Some(s), Some(m)) = (self.sights.get(&area), v.as_object_mut()) {
            m.insert("period".into(), s.period.json());
        }
        v
    }

    pub fn has(&self, area: Area) -> bool {
        self.sights.contains_key(&area)
    }

    pub fn period(&self, area: Area) -> Option<Period> {
        self.sights.get(&area).map(|s| s.period)
    }

    /// The area that a command is about.
    pub fn area(&self, a: Option<Area>) -> Option<Area> {
        a.filter(|a| self.has(*a)).or(self.ex.last).or(self.sights.keys().next().copied())
    }

    pub fn set_period(&mut self, cx: &mut Cx, area: Area, p: Period) {
        let to = self.scales.iter().find(|s| s.1 == p.scale).map(|s| s.0);
        let Some(s) = self.sights.get_mut(&area) else { return };
        if s.period == p {
            return;
        }
        let other = s.period.scale != p.scale;
        s.period = p;
        cx.changed(area);
        if self.both && other && let Some(name) = to && s.seek.as_deref() != Some(name) {
            let saved = self.ex.shelf.borrow().seeks.iter().find(|x| x.name == name).cloned();
            if let (Some(e), Some(x)) = (self.ex.get(area), saved) {
                e.take(&x);
            }
        }
    }

    /// Fills the list if the period or anything in it has changed (`mark`). None: not all of it is there yet, so it is
    /// asked for again.
    pub fn fill(&mut self, area: Area, mark: u64, all: impl FnOnce(Period) -> Option<Vec<Item>>) {
        let shown = self.ex.get(area).and_then(|e| e.shown());
        let scale = shown.as_deref().and_then(|s| self.scale(s));
        let Some(s) = self.sights.get_mut(&area) else { return };
        if s.seek != shown {
            if let (Some(k), true) = (scale, shown.is_some()) {
                s.period.scale = k;
            }
            s.seek = shown;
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
        self.sights.values_mut().for_each(|s| s.built = None);
    }

    #[expect(clippy::too_many_arguments)]
    pub fn strip(&mut self, ui: &mut Ui, cx: &mut Cx, area: Area, scales: &[Scale], now: &Now, marked: &dyn Fn(Date) -> bool, more: impl FnOnce(&mut Ui)) {
        let Some(mut p) = self.period(area) else { return };
        if strip(ui, &mut p, scales, now, marked, more) {
            self.set_period(cx, area, p);
        }
    }
}
