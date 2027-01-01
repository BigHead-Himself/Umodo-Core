//! A day, a week, a month or a year.

use super::clock::day_start;
use jiff::civil::{Date, date};
use serde_json::{Value, json};
use umodo_formats::time::Now;
use umodo_formats::words::day::{MONTHS, add_days, add_months, monday, say};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Scale {
    #[default]
    Day,
    Week,
    Month,
    Year,
}

impl Scale {
    pub const ALL: [Scale; 4] = [Scale::Day, Scale::Week, Scale::Month, Scale::Year];
    pub fn title(self) -> &'static str {
        ["Day", "Week", "Month", "Year"][self as usize]
    }
    pub fn name(self) -> &'static str {
        ["day", "week", "month", "year"][self as usize]
    }
    pub fn read(s: &str) -> Option<Scale> {
        Scale::ALL.into_iter().find(|x| x.name() == s)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Period {
    pub scale: Scale,
    /// The day that is selected. It stays in sight when the scale changes.
    pub day: Date,
}

impl Period {
    pub fn new(scale: Scale, day: Date) -> Period {
        Period { scale, day }
    }

    /// The first day, and the one after the last.
    pub fn days(&self) -> (Date, Date) {
        let d = self.day;
        match self.scale {
            Scale::Day => (d, add_days(d, 1)),
            Scale::Week => (monday(d), add_days(monday(d), 7)),
            Scale::Month => (d.first_of_month(), add_days(d.last_of_month(), 1)),
            Scale::Year => (date(d.year(), 1, 1), date(d.year() + 1, 1, 1)),
        }
    }

    pub fn span(&self, now: &Now) -> (i64, i64) {
        let (a, b) = self.days();
        (day_start(a, now), day_start(b, now))
    }

    pub fn step(&mut self, n: i64) {
        self.day = match self.scale {
            Scale::Day => add_days(self.day, n),
            Scale::Week => add_days(self.day, 7 * n),
            Scale::Month => add_months(self.day, n),
            Scale::Year => add_months(self.day, 12 * n),
        };
    }

    /// "December 21 to 27, 2026"
    pub fn say(&self, today: Date) -> String {
        let (a, b) = self.days();
        let b = add_days(b, -1);
        let m = |d: Date| MONTHS[d.month() as usize - 1];
        match self.scale {
            Scale::Day => {
                let s = say(a, today);
                let far = (a - today).get_days().abs();
                if far < 7 { format!("{s}, {} {}", m(a), a.day()) } else { s }
            }
            Scale::Week if a.month() == b.month() => format!("{} {} to {}, {}", m(a), a.day(), b.day(), a.year()),
            Scale::Week if a.year() == b.year() => format!("{} {} to {} {}, {}", m(a), a.day(), m(b), b.day(), a.year()),
            Scale::Week => format!("{} {}, {} to {} {}, {}", m(a), a.day(), a.year(), m(b), b.day(), b.year()),
            Scale::Month => format!("{} {}", m(a), a.year()),
            Scale::Year => a.year().to_string(),
        }
    }

    pub fn json(&self) -> Value {
        json!({"scale": self.scale.name(), "day": self.day.to_string()})
    }
    pub fn read(v: &Value) -> Option<Period> {
        Some(Period { scale: Scale::read(v["scale"].as_str()?)?, day: v["day"].as_str()?.parse().ok()? })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn periods() {
        let today = date(2026, 11, 18);
        let mut p = Period::new(Scale::Week, date(2026, 12, 24));
        assert_eq!(p.say(today), "December 21 to 27, 2026");
        p.step(1);
        assert_eq!(p.say(today), "December 28, 2026 to January 3, 2027");
        p.scale = Scale::Month;
        assert_eq!(p.say(today), "December 2026");
        assert_eq!(p.days(), (date(2026, 12, 1), date(2027, 1, 1)));
        p.scale = Scale::Day;
        assert_eq!(p.say(date(2026, 12, 31)), "Today, December 31");
        assert_eq!(Period::read(&p.json()), Some(p));
    }
}
