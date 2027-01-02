//! Areas with results whose things have a time. Which stretch it is, the search says, `when:this-week`, so that the same search finds
//! the same things elsewhere. Here it is a [`Period`], for the strip that sets it and for views of the app's own.

use super::{Explorer, Explores, Saved};
use crate::cx::Cx;
use crate::kit::{Period, Scale};
use crate::parts::kit::strip;
use crate::say::Area;
use crate::ui::Ui;
use jiff::civil::Date;
use serde_json::Value;
use std::collections::BTreeMap;
use umodo_formats::time::Now;

/// The areas with results of an app whose things have a time.
pub struct Timed {
    pub ex: Explores,
    /// What was in sight last. Its day stays in sight when the scale changes.
    all: BTreeMap<Area, Period>,
    /// Which scale a saved search is for.
    scales: Vec<(&'static str, Scale)>,
    /// Choosing a scale chooses its saved search too.
    pub both: bool,
    now: Now,
}

impl Timed {
    /// `make`: what shows the things of an area.
    pub fn new(kinds: &[&str], scales: Vec<(&'static str, Scale)>, seeks: Vec<Saved>, make: impl Fn(&str) -> Explorer + 'static) -> Timed {
        let ex = Explores::new(kinds, seeks, move |kind| {
            let mut e = make(kind);
            e.own_period = true;
            e
        });
        Timed { ex, all: BTreeMap::new(), scales, both: false, now: Now::here() }
    }

    /// True: it is an area with results.
    pub fn open(&mut self, cx: &mut Cx, area: Area, kind: &str, state: &Value) -> bool {
        if !self.ex.open(cx, area, kind) {
            return false;
        }
        self.now = cx.now();
        let today = self.now.local().date();
        let was = Period::read(&state["period"]);
        self.all.insert(area, was.unwrap_or(Period::new(Scale::default(), today)));
        // Before 0.1.1 the time wasn't a part of the search.
        if let Some(p) = was {
            self.ex.set_when(area, &p.text(today));
        }
        true
    }

    pub fn close(&mut self, area: Area) {
        self.all.remove(&area);
        self.ex.close(area);
    }

    pub fn has(&self, area: Area) -> bool {
        self.all.contains_key(&area)
    }

    /// What is in sight. A stretch that is no day, week, month or year counts as the one that is most like it.
    pub fn period(&self, area: Area) -> Option<Period> {
        let was = *self.all.get(&area)?;
        let Some(p) = self.ex.when(area).and_then(|t| Period::of(&t, &self.now)) else { return Some(was) };
        let (from, to) = p.days();
        Some(if (from..to).contains(&was.day) { Period { day: was.day, ..p } } else { p })
    }

    /// The area that a command is about.
    pub fn area(&self, a: Option<Area>) -> Option<Area> {
        a.filter(|a| self.has(*a)).or(self.ex.last).or(self.all.keys().next().copied())
    }

    pub fn set_period(&mut self, area: Area, p: Period) {
        let Some(was) = self.period(area) else { return };
        self.all.insert(area, p);
        if was.scale == p.scale && was.days() == p.days() {
            return;
        }
        let to = self.scales.iter().find(|s| s.1 == p.scale).map(|s| s.0);
        if self.both && was.scale != p.scale && let Some(name) = to && self.ex.shown(area).as_deref() != Some(name) {
            self.ex.show(area, name);
        }
        self.ex.set_when(area, &p.text(self.now.local().date()));
    }

    /// The strip that sets the period. `marked`: the days of its calendar that have something.
    pub fn strip(&mut self, ui: &mut Ui, area: Area, scales: &[Scale], now: &Now, marked: &dyn Fn(Date) -> bool, more: impl FnOnce(&mut Ui)) {
        self.now = now.clone();
        let Some(mut p) = self.period(area) else { return };
        self.all.insert(area, p);
        if strip(ui, &mut p, scales, now, marked, more) {
            self.set_period(area, p);
        }
    }
}
