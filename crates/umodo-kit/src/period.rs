//! Which stretch of time is in sight, for everything that is shown by day, week, month or year.

use crate::clock::day_start;
use egui::Ui;
use jiff::civil::{Date, date};
use metalcore::widgets::time::{MONTHS, add_days, add_months, monday, say};
use metalcore::{Btn, Choice, Day, Drop, Metal};
use serde_json::{Value, json};
use umodo_formats::time::Now;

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

/// Today, back, on, the period in sight with a calendar, and the scales. True: something has changed.
pub fn strip(ui: &mut Ui, p: &mut Period, scales: &[Scale], now: &Now, marked: &dyn Fn(Date) -> bool, more: impl FnOnce(&mut Ui)) -> bool {
    let today = now.local().date();
    let before = *p;
    metalcore::row(ui, |ui| {
        let (a, b) = p.days();
        if ui.add(Btn::new("Today").tip("Go to today").on(a <= today && today < b)).clicked() {
            p.day = today;
        }
        if ui.add(Btn::new("").icon("chevron-left").tip("Previous").hot("Ctrl+Left")).clicked() {
            p.step(-1);
        }
        if ui.add(Btn::new("").icon("chevron-right").tip("Next").hot("Ctrl+Right")).clicked() {
            p.step(1);
        }
        let mut day = Some(p.day);
        if Day::new(&mut day, today).text(p.say(today)).tip("Go to another day").marked(marked).show(ui).changed() {
            p.day = day.unwrap_or(p.day);
        }
        more(ui);
        if scales.len() > 1 {
            // The scales stand at the end, in one button if there is no room.
            let wide = scales.len() as f32 * 58.0;
            let room = ui.available_width();
            if room > wide {
                ui.add_space(room - wide - 6.0);
                for s in scales {
                    if ui.hbtn(p.scale == *s, "", s.title(), &format!("Show a {}", s.name())).clicked() {
                        p.scale = *s;
                    }
                }
            } else {
                let mut n = scales.iter().position(|s| *s == p.scale);
                Drop::new(scales.iter().map(|s| Choice::new("", s.title()))).tip("How much is in sight").show(ui, &mut n);
                if let Some(n) = n {
                    p.scale = scales[n];
                }
            }
        }
    });
    before != *p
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
