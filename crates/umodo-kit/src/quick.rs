//! One line of plain words that becomes a thing: "Dentist Friday 15:00", "200 g of rice". It is read while it is typed,
//! without an AI. What isn't understood stays in the title.

use egui::{Key, Ui, vec2};
use jiff::civil::Date;
use metalcore::widgets::flow::scroll_x;
use metalcore::widgets::time::{MONTHS, add_days, say};
use metalcore::{Btn, Field};
use umodo_formats::time::Now;

/// How often something comes again.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Every {
    Day,
    Weekday,
    Week,
    Month,
    Year,
}

impl Every {
    pub fn name(self) -> &'static str {
        ["day", "weekday", "week", "month", "year"][self as usize]
    }
    pub fn read(s: &str) -> Option<Every> {
        [Every::Day, Every::Weekday, Every::Week, Every::Month, Every::Year].into_iter().find(|e| e.name() == s)
    }
}

/// What a line says.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Read {
    /// What wasn't understood otherwise.
    pub title: String,
    pub day: Option<Date>,
    /// The last day, if there are several.
    pub until: Option<Date>,
    /// Milliseconds since midnight.
    pub from: Option<i64>,
    pub to: Option<i64>,
    /// How long, in milliseconds.
    pub long: Option<i64>,
    /// A number with its unit: 200, "g".
    pub amount: Option<(f64, String)>,
    pub every: Option<Every>,
    pub tags: Vec<String>,
}

const DAYS: [&str; 7] = ["monday", "tuesday", "wednesday", "thursday", "friday", "saturday", "sunday"];

fn number(s: &str) -> Option<f64> {
    s.replace(',', ".").parse().ok().filter(|_| s.starts_with(|c: char| c.is_ascii_digit()))
}

/// "15:00", "15:30", "3pm", "3:30pm", "15h".
fn time(s: &str) -> Option<i64> {
    let s = s.trim_end_matches([',', '.']);
    let (body, plus, short) = if let Some(b) = s.strip_suffix("pm") { (b, true, true) } else if let Some(b) = s.strip_suffix("am") { (b, false, true) } else { (s, false, false) };
    let (h, m) = match body.split_once(':') {
        Some((h, m)) if m.len() == 2 => (h.parse::<i64>().ok()?, m.parse::<i64>().ok()?),
        None if short => (body.parse::<i64>().ok()?, 0),
        _ => return None,
    };
    let h = if short { h % 12 + if plus { 12 } else { 0 } } else { h };
    (h < 24 && m < 60).then_some((h * 60 + m) * 60_000)
}

fn split_unit(s: &str) -> Option<(f64, &str)> {
    let n = s.find(|c: char| !(c.is_ascii_digit() || c == '.' || c == ','))?;
    Some((number(&s[..n])?, &s[n..]))
}

fn length(n: f64, unit: &str) -> Option<i64> {
    let ms = match unit {
        "min" | "mins" | "minute" | "minutes" => 60_000.0,
        "h" | "hr" | "hour" | "hours" => 3_600_000.0,
        "s" | "sec" | "seconds" => 1000.0,
        _ => return None,
    };
    Some((n * ms) as i64)
}

fn month(s: &str) -> Option<i8> {
    let s = s.trim_end_matches(['.', ',']);
    (s.len() >= 3).then(|| MONTHS.iter().position(|m| m.to_lowercase().starts_with(s))).flatten().map(|n| n as i8 + 1)
}

/// The next day like this one, from today on.
fn next(today: Date, m: i8, d: i8) -> Option<Date> {
    let a = Date::new(today.year(), m, d).ok()?;
    if a < add_days(today, -60) { Date::new(today.year() + 1, m, d).ok() } else { Some(a) }
}

/// Reads a line. `units`: those that an amount can have, as "g" or "cups". Without any, numbers stay in the title.
pub fn read(text: &str, now: &Now, units: &[&str]) -> Read {
    let today = now.local().date();
    let words: Vec<&str> = text.split_whitespace().collect();
    let low: Vec<String> = words.iter().map(|w| w.to_lowercase()).collect();
    let mut used = vec![false; words.len()];
    let mut r = Read::default();
    let mut n = 0;
    while n < words.len() {
        let w = low[n].as_str();
        let after = low.get(n + 1).map_or("", |s| s.as_str());
        // How many words were understood here.
        let mut got = 0;
        if let Some(t) = words[n].strip_prefix('#').filter(|t| !t.is_empty()) {
            r.tags.push(t.trim_end_matches(',').into());
            got = 1;
        } else if w == "every" || w == "each" {
            if let Some(d) = DAYS.iter().position(|d| after.trim_end_matches('s') == *d || after.len() == 3 && d.starts_with(after)) {
                r.every = Some(Every::Week);
                r.day.get_or_insert(add_days(today, (d as i64 - today.weekday().to_monday_zero_offset() as i64).rem_euclid(7)));
                got = 2;
            } else if let Some(e) = Every::read(after) {
                r.every = Some(e);
                got = 2;
            }
        } else if matches!(w, "daily" | "weekly" | "monthly" | "yearly") {
            r.every = Some([Every::Day, Every::Week, Every::Month, Every::Year][["daily", "weekly", "monthly", "yearly"].iter().position(|x| *x == w).unwrap_or(0)]);
            got = 1;
        } else if matches!(w, "today" | "tomorrow" | "yesterday") && r.day.is_none() {
            r.day = Some(add_days(today, match w { "today" => 0, "tomorrow" => 1, _ => -1 }));
            got = 1;
        } else if w == "in" && number(after).is_some() && low.get(n + 2).is_some_and(|u| matches!(u.trim_end_matches('s'), "day" | "week")) {
            r.day = Some(add_days(today, number(after).unwrap_or(0.0) as i64 * if low[n + 2].starts_with("week") { 7 } else { 1 }));
            got = 3;
        } else if let Some(d) = DAYS.iter().position(|d| (w.trim_end_matches([',', '.']) == *d || w.len() == 3 && d.starts_with(w)) && r.day.is_none()) {
            // The next one, or the one a week later if somebody says so.
            let far = (d as i64 - today.weekday().to_monday_zero_offset() as i64).rem_euclid(7);
            let later = n > 0 && low[n - 1] == "next";
            r.day = Some(add_days(today, if far == 0 { 7 } else { far } + if later && far != 0 && far < 4 { 7 } else { 0 }));
            if later {
                used[n - 1] = true;
            }
            got = 1;
        } else if let (Some(m), Some(d)) = (month(w), after.trim_end_matches([',', '.']).parse::<i8>().ok().filter(|d| (1..=31).contains(d))) {
            r.day = next(today, m, d);
            got = 2;
        } else if let (Some(d), Some(m)) = (w.trim_end_matches('.').parse::<i8>().ok().filter(|d| (1..=31).contains(d)), month(after)) {
            r.day = next(today, m, d);
            got = 2;
        } else if let Ok(d) = w.parse::<Date>().and_then(|d| if w.len() == 10 { Ok(d) } else { "".parse() }) {
            r.day = Some(d);
            got = 1;
        } else if let Some((a, b)) = w.split_once(['-', '–']).and_then(|(a, b)| Some((time(a).or_else(|| time(&format!("{a}:00")))?, time(b)?))) {
            (r.from, r.to) = (Some(a), Some(b));
            got = 1;
        } else if let Some(t) = time(w) {
            if r.from.is_none() {
                r.from = Some(t);
                got = 1;
            } else if r.to.is_none() {
                r.to = Some(t);
                got = 1;
            }
        } else if let Some((v, u)) = split_unit(w).filter(|x| !x.1.is_empty()) {
            if let Some(l) = length(v, u) {
                r.long = Some(l);
                got = 1;
            } else if units.contains(&u) && r.amount.is_none() {
                r.amount = Some((v, u.into()));
                got = 1;
            }
        } else if let Some(v) = number(w) {
            if let Some(l) = length(v, after).filter(|_| !units.contains(&after)) {
                r.long = Some(l);
                got = 2;
            } else if units.contains(&after) && r.amount.is_none() {
                r.amount = Some((v, after.into()));
                got = 2;
            } else if !units.is_empty() && r.amount.is_none() && n == 0 {
                r.amount = Some((v, String::new()));
                got = 1;
            }
        }
        if got > 0 {
            used[n..(n + got).min(words.len())].iter_mut().for_each(|u| *u = true);
            // Small words that only led there: "at 15:00", "200 g of rice", "from 15:00 to 16:00".
            if n > 0 && !used[n - 1] && matches!(low[n - 1].as_str(), "at" | "on" | "for" | "from" | "to" | "until" | "till" | "-" | "–" | "next" | "this") {
                used[n - 1] = true;
            }
            if r.amount.is_some() && low.get(n + got).is_some_and(|w| w == "of") && n == 0 {
                used[n + got] = true;
            }
        }
        n += got.max(1);
    }
    r.title = words.iter().zip(&used).filter(|x| !x.1).map(|x| *x.0).collect::<Vec<_>>().join(" ");
    r
}

/// A part of what was understood, as it is shown: its icon and its value.
#[derive(Clone, Debug, PartialEq)]
pub struct Word {
    pub icon: String,
    pub text: String,
}

fn clock(ms: i64) -> String {
    format!("{:02}:{:02}", ms / 3_600_000, ms / 60_000 % 60)
}

impl Read {
    pub fn words(&self, now: &Now) -> Vec<Word> {
        let today = now.local().date();
        let w = |icon: &str, text: String| Word { icon: icon.into(), text };
        let mut l = vec![];
        if let Some((n, u)) = &self.amount {
            l.push(w("scale", format!("{n} {u}").trim().into()));
        }
        if let Some(d) = self.day {
            l.push(w("calendar", say(d, today)));
        }
        if let Some(f) = self.from {
            l.push(w("clock", match self.to { Some(t) => format!("{} – {}", clock(f), clock(t)), None => clock(f) }));
        }
        if let Some(d) = self.long {
            l.push(w("timer", metalcore::widgets::lanes::duration(d as f64 * 1000.0)));
        }
        if let Some(e) = self.every {
            l.push(w("repeat", format!("every {}", e.name())));
        }
        l.extend(self.tags.iter().map(|t| w("tag", t.clone())));
        l
    }
}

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
        let mut out = None;
        ui.vertical(|ui| {
            let used = ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 3.0;
                let w = ui.available_width() - 30.0;
                let f = Field::new(&mut self.text).id(egui::Id::unique(("quick", id))).icon("plus").faint(example).wide(w).clear().focus(std::mem::take(&mut self.focus)).tip("Type it in plain words").show(ui);
                let go = ui.add(Btn::new("").icon("corner-down-left").tip("Add").hot("Enter")).clicked();
                if (go || f.entered) && !self.text.trim().is_empty() {
                    out = Some(Added::Text(std::mem::take(&mut self.text)));
                    self.focus = true;
                }
                f.has_focus() || f.lost_focus() && !ui.input(|i| i.key_pressed(Key::Escape))
            }).inner;
            // What is below doesn't move while the mouse is pressed on it.
            let key = ui.scope_id().with(("used", id));
            let held = ui.input(|i| i.pointer.any_down() || i.pointer.any_released());
            let used = ui.data_mut(|d| {
                let was = d.get_temp_mut_or_default::<bool>(key);
                *was = used || *was && held;
                *was
            });
            if !self.text.trim().is_empty() && !words.is_empty() {
                scroll_x(ui, ("words", id), |ui| {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing = vec2(4.0, 2.0);
                        for w in words {
                            metalcore::show::chip(ui, &w.icon, &w.text, None);
                        }
                    });
                });
            } else if used && self.text.trim().is_empty() && !before.is_empty() {
                scroll_x(ui, ("before", id), |ui| {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing = vec2(4.0, 2.0);
                        for (n, (icon, text)) in before.iter().enumerate() {
                            if ui.add(Btn::new(text.as_str()).icon(icon.as_str()).small().tip("Add it again")).clicked() {
                                out = Some(Added::Again(n));
                            }
                        }
                    });
                });
            }
        });
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use jiff::civil::date;

    #[test]
    fn lines_are_read() {
        // A Wednesday.
        let now = Now::fixed("2026-11-18T14:30:00Z");
        let h = 3_600_000;
        let r = read("Dentist Friday 15:00", &now, &[]);
        assert_eq!((r.title.as_str(), r.day, r.from), ("Dentist", Some(date(2026, 11, 20)), Some(15 * h)));
        let r = read("Lunch with Ana tomorrow from 12:30 to 13:45 #friends", &now, &[]);
        assert_eq!((r.title.as_str(), r.day, r.from, r.to), ("Lunch with Ana", Some(date(2026, 11, 19)), Some(12 * h + 30 * 60_000), Some(13 * h + 45 * 60_000)));
        assert_eq!(r.tags, ["friends"]);
        let r = read("Rehearsal every monday at 7pm for 90 min", &now, &[]);
        assert_eq!((r.title.as_str(), r.day, r.from, r.long, r.every), ("Rehearsal", Some(date(2026, 11, 23)), Some(19 * h), Some(90 * 60_000), Some(Every::Week)));
        let r = read("Trip to Lisbon 12 January", &now, &[]);
        assert_eq!((r.title.as_str(), r.day), ("Trip to Lisbon", Some(date(2027, 1, 12))));
        let r = read("Call 3 people 9:00-10:30", &now, &[]);
        assert_eq!((r.title.as_str(), r.from, r.to), ("Call 3 people", Some(9 * h), Some(10 * h + 30 * 60_000)));
        let r = read("200 g of rice", &now, &["g", "ml", "piece"]);
        assert_eq!((r.title.as_str(), r.amount), ("rice", Some((200.0, "g".into()))));
        let r = read("1,5 cups milk at 8:15", &now, &["g", "cups"]);
        assert_eq!((r.title.as_str(), r.amount, r.from), ("milk", Some((1.5, "cups".into())), Some(8 * h + 15 * 60_000)));
        let r = read("2 eggs", &now, &["g"]);
        assert_eq!((r.title.as_str(), r.amount), ("eggs", Some((2.0, String::new()))));
        assert_eq!(read("Meeting next friday", &now, &[]).day, Some(date(2026, 11, 27)));
        assert_eq!(read("Report in 2 weeks", &now, &[]).day, Some(date(2026, 12, 2)));
    }
}
