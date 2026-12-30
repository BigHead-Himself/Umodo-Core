//! How results are put in order, in groups and in bundles.
//!
//! ```text
//! rating desc                the best first
//! p.album.year               by an info of something it is connected with
//! modified by month          one group for each month
//! size by 100mb              one for each step of 100 MB
//! =plays / days(age(added))  by something worked out
//! ```

use crate::formula::{self, Formula};
use crate::infos::InfoPath;
use crate::time::{Now, Time, Unit, around, length, read_duration};
use crate::value::{Value, number, read_size};
use std::collections::HashSet;
use std::fmt;

/// How wide the bundles are that values are put in.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Step {
    /// Each different value is a bundle of its own.
    Each,
    /// Of numbers: `0.1`, `100mb`.
    Number(f64),
    /// Of times, by the calendar, and of durations: `month`, `quarter`, `15 minutes`.
    Time(u32, Unit),
    /// Of texts, by how they begin: `letter`, `2 letters`.
    Letters(u32),
}

fn word(u: Unit) -> &'static str {
    match u {
        Unit::Micro => "microsecond",
        Unit::Milli => "millisecond",
        Unit::Second => "second",
        Unit::Minute => "minute",
        Unit::Hour => "hour",
        Unit::Day => "day",
        Unit::Week => "week",
        Unit::Month => "month",
        Unit::Year => "year",
    }
}

/// 0.30000000000000004 is 0.3.
fn tidy(x: f64) -> f64 {
    format!("{x:.11e}").parse().unwrap_or(x)
}

impl Step {
    pub fn read(text: &str) -> Option<Step> {
        let t = text.trim().to_lowercase();
        match t.as_str() {
            "each" | "off" | "none" | "0" => return Some(Step::Each),
            "letter" | "letters" | "first letter" => return Some(Step::Letters(1)),
            "quarter" => return Some(Step::Time(3, Unit::Month)),
            "semester" | "half-year" => return Some(Step::Time(6, Unit::Month)),
            "decade" => return Some(Step::Time(10, Unit::Year)),
            "century" => return Some(Step::Time(100, Unit::Year)),
            _ => {}
        }
        if let Some(n) = t.strip_suffix("letters").and_then(|n| n.trim().parse().ok()) {
            return (1..=9).contains(&n).then_some(Step::Letters(n));
        }
        if let Ok(n) = t.parse::<f64>() {
            return (n.is_finite() && n > 0.0).then_some(Step::Number(n));
        }
        let one = if t.starts_with(|c: char| c.is_ascii_digit() || c == '.') { t.clone() } else { format!("1 {t}") };
        if let Some((all, mut unit)) = read_duration(&one) {
            // 1.5 hours are 90 minutes.
            while all % length(unit) != 0 {
                unit = match unit {
                    Unit::Year => Unit::Month,
                    Unit::Month | Unit::Week => Unit::Day,
                    Unit::Day => Unit::Hour,
                    Unit::Hour => Unit::Minute,
                    Unit::Minute => Unit::Second,
                    Unit::Second => Unit::Milli,
                    _ => Unit::Micro,
                };
            }
            return u32::try_from(all / length(unit)).ok().filter(|n| *n > 0).map(|n| Step::Time(n, unit));
        }
        read_size(&t).filter(|s| s.0 > 0.0).map(|s| Step::Number(s.0))
    }

    /// The bundle that a value lies in: where it begins, and where the next one does. None if this step can't be taken
    /// with such a value.
    pub fn of(&self, v: &Value, now: &Now) -> Option<(Value, Option<Value>)> {
        match *self {
            Step::Each => Some((v.clone(), None)),
            Step::Letters(n) => {
                let s = crate::fold::fold(v.say().trim());
                let c = s.chars().next()?;
                let begin = if n == 1 && c.is_ascii_digit() { "0-9".to_string() } else { s.chars().take(n as usize).collect::<String>().to_uppercase() };
                Some((Value::Text(begin), None))
            }
            Step::Number(n) => {
                let x = v.number()?;
                let i = (x / n + 1e-9).floor();
                let at = |i: f64| match v {
                    Value::Amount(_, u) => Value::Amount(tidy(i * n), u.clone()),
                    _ => Value::Number(tidy(i * n)),
                };
                Some((at(i), Some(at(i + 1.0))))
            }
            Step::Time(n, unit) => {
                if let Value::Duration(d) = v {
                    let l = i64::from(n) * length(unit);
                    let i = d.div_euclid(l);
                    return Some((Value::Duration(i * l), Some(Value::Duration((i + 1) * l))));
                }
                let t = v.span(&now.zone)?.from;
                if t == i64::MIN {
                    return None;
                }
                let (a, b) = around(t, n, unit, now)?;
                let say = |d: jiff::civil::DateTime| {
                    let t = Time { at: d, exact: if unit == Unit::Week { Unit::Day } else { unit }, offset: None };
                    Value::Time(t, t.say())
                };
                Some((say(a), Some(say(b))))
            }
        }
    }

    /// The finest step with which these different values make no more than `most` bundles.
    pub fn fit(l: &[Value], most: usize, now: &Now) -> Step {
        if l.len() <= most || most == 0 {
            return Step::Each;
        }
        let few = |s: &Step| {
            let mut seen = HashSet::new();
            l.iter().filter_map(|v| s.of(v, now)).all(|x| seen.insert(x.0.say()) || true) && seen.len() <= most
        };
        if l.iter().all(|v| matches!(v, Value::Number(_) | Value::Amount(..))) {
            let n = l.iter().filter_map(Value::number);
            let (least, last) = n.fold((f64::MAX, f64::MIN), |(a, b), x| (a.min(x), b.max(x)));
            if !(last - least).is_finite() || last <= least {
                return Step::Each;
            }
            // 1, 2, 5, 10, 20…, beginning with one that is surely wide enough.
            let nice = |i: i32| [1.0, 2.0, 5.0][i.rem_euclid(3) as usize] * 10f64.powi(i.div_euclid(3));
            let mut i = ((last - least) / most as f64).log10().floor() as i32 * 3 - 1;
            while !few(&Step::Number(tidy(nice(i)))) && i < 1000 {
                i += 1;
            }
            // Values that lie close together in a few places allow finer ones.
            while i > -1000 && few(&Step::Number(tidy(nice(i - 1)))) {
                i -= 1;
            }
            return Step::Number(tidy(nice(i)));
        }
        if l.iter().all(|v| matches!(v, Value::Time(..) | Value::Between(..) | Value::Duration(_))) {
            use Unit::*;
            let steps = [
                (1, Second),
                (5, Second),
                (15, Second),
                (1, Minute),
                (5, Minute),
                (15, Minute),
                (1, Hour),
                (6, Hour),
                (1, Day),
                (1, Week),
                (1, Month),
                (3, Month),
                (1, Year),
                (10, Year),
                (100, Year),
            ];
            return steps.into_iter().map(|(n, u)| Step::Time(n, u)).find(few).unwrap_or(Step::Time(1000, Year));
        }
        Step::Each
    }
}

impl fmt::Display for Step {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Step::Each => write!(f, "each"),
            Step::Number(n) => write!(f, "{}", number(*n)),
            Step::Time(1, u) => write!(f, "{}", word(*u)),
            Step::Time(n, u) => write!(f, "{n} {}s", word(*u)),
            Step::Letters(1) => write!(f, "letter"),
            Step::Letters(n) => write!(f, "{n} letters"),
        }
    }
}

/// What is shown of a result, or what results are sorted or grouped by.
#[derive(Clone, Debug, PartialEq)]
pub enum What {
    Info(InfoPath),
    Formula(Box<Formula>),
}

impl What {
    /// `rating`, `p.album.year`, `↑ Album ~ Year`, `=size / 1mb`. The error says what is wrong.
    pub fn read(text: &str) -> Result<What, String> {
        let t = text.trim();
        match t.strip_prefix('=') {
            Some(f) => formula::parse(f).map(|f| What::Formula(Box::new(f))).map_err(|e| format!("the formula can't be read: {}", e.say)),
            None => InfoPath::read(t)
                .map(What::Info)
                .ok_or_else(|| if t.is_empty() { "no info is named".into() } else { format!("{t} isn't the path of an info, such as rating or p.album.year") }),
        }
    }
}

impl fmt::Display for What {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            What::Info(p) => write!(f, "{p}"),
            What::Formula(x) => write!(f, "={x}"),
        }
    }
}

/// By what results are sorted or grouped: `rating desc`, `modified by month`.
#[derive(Clone, Debug, PartialEq)]
pub struct By {
    pub what: What,
    pub step: Option<Step>,
    /// From the largest, the newest or Z down.
    pub down: bool,
}

impl By {
    pub fn read(text: &str) -> Result<By, String> {
        let t = text.trim();
        let (t, down) = match t.rsplit_once(char::is_whitespace) {
            Some((a, "desc")) => (a.trim_end(), true),
            Some((a, "asc")) => (a.trim_end(), false),
            _ => (t, false),
        };
        // An info can have a name like "made by hand" too: only a step makes the word mean something.
        let split = t.rmatch_indices(" by ").find_map(|(i, _)| Step::read(&t[i + 4..]).map(|s| (&t[..i], Some(s))));
        let (what, step) = split.unwrap_or((t, None));
        Ok(By { what: What::read(what)?, step, down })
    }

    /// Several, with `;` between them: `rating desc; title`.
    pub fn list(text: &str) -> Result<Vec<By>, String> {
        split(text).into_iter().map(By::read).collect()
    }
}

/// The parts between the `;` of a text, but not those inside of a formula.
pub fn split(text: &str) -> Vec<&str> {
    let (mut out, mut from, mut quoted, mut depth) = (vec![], 0, false, 0);
    for (i, c) in text.char_indices().chain([(text.len(), ';')]) {
        match c {
            '"' => quoted = !quoted,
            '(' if !quoted => depth += 1,
            ')' if !quoted => depth -= 1,
            ';' if i == text.len() || !quoted && depth <= 0 => {
                out.push(text[from..i].trim());
                from = i + 1;
            }
            _ => {}
        }
    }
    out.retain(|p| !p.is_empty());
    out
}

impl fmt::Display for By {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.what)?;
        if let Some(s) = &self.step {
            write!(f, " by {s}")?;
        }
        if self.down { write!(f, " desc") } else { Ok(()) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn now() -> Now {
        Now::fixed("2026-12-26T13:45:10Z")
    }

    #[test]
    fn steps() {
        for (text, tidy) in [
            ("0.1", "0.1"),
            ("10mb", "10485760"),
            ("month", "month"),
            ("3 months", "3 months"),
            ("quarter", "3 months"),
            ("1h", "hour"),
            ("1.5h", "90 minutes"),
            ("15m", "15 minutes"),
            ("1 week", "week"),
            ("letter", "letter"),
            ("2 letters", "2 letters"),
            ("off", "each"),
            ("decade", "10 years"),
            ("days", "day"),
        ] {
            let s = Step::read(text).unwrap();
            assert_eq!(s.to_string(), tidy, "{text}");
            assert_eq!(Step::read(tidy), Some(s), "{tidy}");
        }
        for bad in ["", "-1", "hand", "0 days", "nan", "inf", "mb", "20 letters"] {
            assert_eq!(Step::read(bad), None, "{bad}");
        }
    }

    #[test]
    fn bundles() {
        let of = |s: &str, v: serde_json::Value| {
            Step::read(s).unwrap().of(&Value::read(&v, None), &now()).map(|(a, b)| (a.say(), b.map_or(String::new(), |b| b.say())))
        };
        let is = |a: &str, b: &str| Some((a.to_string(), b.to_string()));
        assert_eq!(of("0.1", json!(0.3)), is("0.3", "0.4"));
        assert_eq!(of("0.1", json!(0.7)), is("0.7", "0.8"));
        assert_eq!(of("0.1", json!(0.65)), is("0.6", "0.7"));
        assert_eq!(of("5", json!(-3)), is("-5", "0"));
        assert_eq!(of("10", json!({"amount": 1255, "unit": "EUR"})), is("1250 EUR", "1260 EUR"));
        assert_eq!(of("month", json!("2026-12-26T10:00Z")), is("2026-12", "2027-01"));
        assert_eq!(of("quarter", json!("2026-05-01")), is("2026-04", "2026-07"));
        assert_eq!(of("semester", json!("2026-12-26")), is("2026-07", "2027-01"));
        assert_eq!(of("week", json!("2026-12-26")), is("2026-12-21", "2026-12-28"));
        assert_eq!(of("2 weeks", json!("2026-12-26")), of("2 weeks", json!("2026-12-21")));
        assert_eq!(of("day", json!("2026-12-26T23:59:59Z")), is("2026-12-26", "2026-12-27"));
        assert_eq!(of("30m", json!("2026-12-26T23:45:00Z")), is("2026-12-26T23:30", "2026-12-27T00:00"));
        assert_eq!(of("hour", json!("2026-12-26T09:12:03Z")), is("2026-12-26T09", "2026-12-26T10"));
        assert_eq!(of("decade", json!(1965)), is("1960", "1970"));
        assert_eq!(of("1m", json!({"duration": "3m20s"})), is("3m", "4m"));
        assert_eq!(of("letter", json!("École")), is("E", ""));
        assert_eq!(of("letter", json!("99 Luftballons")), is("0-9", ""));
        assert_eq!(of("month", json!("no time")), None);
        assert_eq!(of("0.1", json!("no number")), None);
        assert_eq!(of("each", json!("x")), is("x", ""));
    }

    #[test]
    fn a_fitting_step() {
        let fit = |l: Vec<serde_json::Value>| Step::fit(&l.iter().map(|v| Value::read(v, None)).collect::<Vec<_>>(), 100, &now()).to_string();
        assert_eq!(fit((0..100).map(|i| json!(i)).collect()), "each");
        assert_eq!(fit((0..1000).map(|i| json!(i)).collect()), "10");
        assert_eq!(fit((0..1001).map(|i| json!(i)).collect()), "20");
        assert_eq!(fit((0..150).map(|i| json!(f64::from(i) / 1000.0)).collect()), "0.002");
        // Two clouds far away from each other.
        assert_eq!(fit((0..100).flat_map(|i| [json!(i), json!(1_000_000 + i)]).collect()), "2");
        assert_eq!(fit((0..365).map(|i| json!(crate::time::utc_text(i * crate::time::DAY)[..10].to_string())).collect()), "week");
        assert_eq!(fit((0..500).map(|i| json!(format!("name {i}"))).collect()), "each");
    }

    #[test]
    fn sorted_and_grouped_by() {
        for (text, tidy) in [
            ("rating desc", "rating desc"),
            ("rating", "rating"),
            (" title asc ", "title"),
            ("modified by month", "modified by month"),
            ("modified by month desc", "modified by month desc"),
            ("made by hand", "made by hand"),
            ("made by hand by letter", "made by hand by letter"),
            ("p.album.year by decade", "p.album.year by 10 years"),
            ("=plays / days(age(added)) desc", "=plays / days(age(added)) desc"),
            ("↑ Album ~ Birth Year", "p.Album.Birth Year"),
        ] {
            let b = By::read(text).unwrap();
            assert_eq!(b.to_string(), tidy, "{text}");
            assert_eq!(By::read(tidy).unwrap(), b);
        }
        for bad in ["", "=(", "a..b", "desc"] {
            assert!(By::read(bad).is_err() || bad == "desc", "{bad}");
        }
        let l = By::list("rating desc; =if(a, \"x;y\", 2) ;title;").unwrap();
        assert_eq!(l.iter().map(By::to_string).collect::<Vec<_>>(), ["rating desc", "=if(a, \"x;y\", 2)", "title"]);
    }
}
