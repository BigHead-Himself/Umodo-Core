//! How far along a goal is.

use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Goal {
    pub icon: String,
    pub name: String,
    pub unit: String,
    pub now: f64,
    /// It counts as reached from here on.
    pub least: Option<f64>,
    /// More than this is too much.
    pub most: Option<f64>,
    pub hue: Option<f32>,
    pub on: bool,
}

impl Goal {
    /// What its whole bar stands for.
    pub fn whole(&self) -> f64 {
        self.most.or(self.least).unwrap_or(0.0)
    }
    /// "120 of 160 g"
    pub fn say(&self) -> String {
        let n = |v: f64| if v.abs() >= 20.0 || v.fract().abs() < 0.05 { format!("{v:.0}") } else { format!("{v:.1}") };
        if self.whole() > 0.0 { format!("{} of {} {}", n(self.now), n(self.whole()), self.unit) } else { format!("{} {}", n(self.now), self.unit) }
    }
    pub fn about(&self) -> String {
        let w = self.whole();
        let left = w - self.now;
        let n = |v: f64| if v.abs() >= 20.0 { format!("{v:.0}") } else { format!("{v:.1}") };
        if w <= 0.0 { format!("{}: {}", self.name, self.say()) } else if left >= 0.0 { format!("{}: {} {} left", self.name, n(left), self.unit) } else { format!("{}: {} {} more than planned", self.name, n(-left), self.unit) }
    }
}
