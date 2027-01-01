//! What an info has to be like. All that the Filters section sets is a piece of a search, so that it can be written into the
//! search bar, saved, and read back.

use umodo_sdk::explore::{InfoKind, Item, Shown};
use serde_json::Value as Json;
use umodo_formats::query::{self, Matcher, Op, Pattern, Query, Test};
pub use umodo_formats::query::Fit;
use umodo_formats::time::Now;
use umodo_formats::value::Value;

/// One of the first tests has to fit, and none of the others.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Want {
    pub is: Vec<Test>,
    pub not: Vec<Test>,
}

fn same(v: &str) -> Test {
    if v.is_empty() { Test::Empty } else { Test::Compare(Op::Same, v.into()) }
}

impl Want {
    /// One of these values. An empty one: it has none.
    pub fn one_of<S: AsRef<str>>(l: &[S]) -> Want {
        Want { is: l.iter().map(|s| same(s.as_ref())).collect(), not: vec![] }
    }
    pub fn test(t: Test) -> Want {
        Want { is: vec![t], not: vec![] }
    }
    pub fn like(fit: Fit, s: &str) -> Want {
        Want::test(Test::Like(Pattern { fit, ..Pattern::text(s) }))
    }
    /// From one to the other. Without one of them, it is open there.
    pub fn between(a: Option<String>, b: Option<String>) -> Want {
        match (a, b) {
            (Some(a), Some(b)) => Want::test(Test::Between(a, b)),
            (Some(a), None) => Want::test(Test::Compare(Op::MoreOrSame, a)),
            (None, Some(b)) => Want::test(Test::Compare(Op::LessOrSame, b)),
            _ => Want::default(),
        }
    }

    /// It lets everything through.
    pub fn is_nothing(&self) -> bool {
        self.is.is_empty() && self.not.is_empty()
    }

    /// As a piece of a search.
    pub fn text(&self, key: &str) -> String {
        let one = |l: &[Test]| (!l.is_empty()).then(|| Query::Key { key: key.into(), tests: l.to_vec() }.to_string());
        [one(&self.is), one(&self.not).map(|s| format!("!{s}"))].into_iter().flatten().collect::<Vec<_>>().join(" ")
    }

    /// The conditions that a text consists of. None: there is something else in it too.
    pub fn read(text: &str) -> Option<Vec<(String, Want)>> {
        let mut out: Vec<(String, Want)> = vec![];
        let l = match query::parse(text).query {
            Query::All(l) => l,
            Query::Any => vec![],
            q => vec![q],
        };
        for q in l {
            let (not, key, tests) = match q {
                Query::Key { key, tests } => (false, key, tests),
                Query::Not(q) => match *q { Query::Key { key, tests } => (true, key, tests), _ => return None },
                _ => return None,
            };
            let n = out.iter().position(|w| w.0 == key).unwrap_or_else(|| { out.push((key, Want::default())); out.len() - 1 });
            let to = if not { &mut out[n].1.not } else { &mut out[n].1.is };
            // Twice the same key means both, which this can't say.
            if !to.is_empty() {
                return None;
            }
            *to = tests;
        }
        Some(out)
    }

    /// The values that a thing may have, if that is all it says; and those that it mustn't have.
    pub fn values(&self) -> Option<(Vec<String>, Vec<String>)> {
        let one = |l: &[Test]| l.iter().map(|t| match t { Test::Compare(Op::Same, s) => Some(s.clone()), Test::Empty => Some(String::new()), _ => None }).collect::<Option<Vec<_>>>();
        Some((one(&self.is)?, one(&self.not)?))
    }

    /// The ends of a stretch, as they were written.
    pub fn ends(&self) -> (Option<String>, Option<String>) {
        match &self.is[..] {
            [Test::Between(a, b)] => (Some(a.clone()), Some(b.clone())),
            [Test::Compare(Op::MoreOrSame | Op::More, a)] => (Some(a.clone()), None),
            [Test::Compare(Op::LessOrSame | Op::Less, b)] => (None, Some(b.clone())),
            [Test::Compare(Op::Same, a)] => (Some(a.clone()), Some(a.clone())),
            [Test::Like(p)] => { let s = p.plain().map(String::from); (s.clone(), s) }
            _ => (None, None),
        }
    }

    pub fn ready(&self, now: &Now) -> Ready {
        let l = |l: &[Test]| l.iter().map(|t| (*t == Test::Empty, Matcher::new(t, now))).collect::<Vec<_>>();
        Ready { is: l(&self.is), not: l(&self.not) }
    }

    /// In a few words, for a title that is folded.
    pub fn say(&self, k: &InfoKind, now: &Now) -> String {
        let value = |s: &str| if s.is_empty() { "None".to_string() } else { match &k.shown {
            Shown::Choice(l) => l.iter().find(|c| c.0 == s).map_or(s.into(), |c| c.1.clone()),
            Shown::Size | Shown::Duration | Shown::Number(_) | Shown::Progress => s.parse::<f64>().map_or(s.into(), |n| k.say(&serde_json::json!(n), now)),
            Shown::Time => PERIODS.iter().find(|w| w.0 == s).map_or_else(|| if s == "now" { "Now".into() } else { k.say(&Json::String(s.into()), now) }, |w| w.1.into()),
            _ => s.to_string(),
        } };
        let stars = |n: &str| format!("{n} star{}", if n == "1" { "" } else { "s" });
        if let Shown::Stars = k.shown {
            match &self.is[..] {
                [Test::Compare(Op::MoreOrSame, n)] => return format!("At least {}", stars(n)),
                [Test::Compare(Op::LessOrSame, n)] => return format!("At most {}", stars(n)),
                [Test::Compare(Op::Same, n)] => return format!("Exactly {}", stars(n)),
                _ => {}
            }
        }
        let one = |t: &Test| match t {
            Test::Empty => "None".to_string(),
            Test::Has => "Any".into(),
            Test::Compare(Op::Same, s) => value(s),
            Test::Compare(Op::MoreOrSame | Op::More, s) => format!("From {}", value(s)),
            Test::Compare(_, s) => format!("Up to {}", value(s)),
            Test::Between(a, b) => PERIODS.iter().find(|w| w.0.split_once("..") == Some((a, b))).map_or_else(|| if a == b { value(a) } else { format!("{} to {}", value(a), value(b)) }, |w| w.1.into()),
            Test::Like(p) => { let s = p.plain().map_or_else(|| t.to_string(), value); match p.fit { Fit::Start => format!("Starts with {s}"), Fit::Whole => s, _ if matches!(k.shown, Shown::Time | Shown::Flag) => s, _ => format!("Contains {s}") } }
        };
        let list = |l: &[Test]| l.iter().map(one).collect::<Vec<_>>().join(" or ");
        match (self.is.is_empty(), self.not.is_empty()) {
            (_, true) => list(&self.is),
            (true, _) => format!("Not {}", list(&self.not)),
            _ => format!("{}, not {}", list(&self.is), list(&self.not)),
        }
    }
}

/// Stretches of time that a filter offers: as the search writes them, and what they are called.
pub const PERIODS: &[(&str, &str)] = &[
    ("today", "Today"),
    ("yesterday", "Yesterday"),
    ("thisweek", "This whole week"),
    ("thismonth", "This whole month"),
    ("thisyear", "This whole year"),
    ("thisweek..now", "Week until now"),
    ("thismonth..now", "Month until now"),
    ("thisyear..now", "Year until now"),
    ("lastweek", "Previous complete week"),
    ("lastmonth", "Previous complete month"),
    ("lastyear", "Previous complete year"),
    ("last7days", "Last 7 days"),
    ("last30days", "Last 30 days"),
    ("last365days", "Last 365 days"),
];

/// What one of those lets through.
pub fn period(word: &str) -> Want {
    match word.split_once("..") {
        Some((a, b)) => Want::between(Some(a.into()), Some(b.into())),
        None => Want::like(Fit::In, word),
    }
}

/// The same, to be tried on many things.
pub struct Ready {
    is: Vec<(bool, Matcher)>,
    not: Vec<(bool, Matcher)>,
}

impl Ready {
    pub fn fits(&self, i: &Item, key: &str, k: Option<&InfoKind>) -> bool {
        let v = i.get(key);
        let empty = match &v { Json::Null => true, Json::Array(a) => a.is_empty(), Json::String(s) => s.is_empty(), _ => false };
        // No stars are as good as 0, and what has no flag says no.
        let v = match k.map(|k| &k.shown) { Some(Shown::Stars) if empty => Value::Number(0.0), Some(Shown::Flag) if empty => Value::Flag(false), _ => Value::read(&v, None) };
        let any = |l: &[(bool, Matcher)]| l.iter().any(|(none, m)| if empty && *none { true } else { !(empty && matches!(v, Value::Json(Json::Null))) && m.matches(&v) });
        (self.is.is_empty() || any(&self.is)) && !any(&self.not)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_filter_is_text_and_back() {
        let l = [
            ("artist", Want { is: vec![same("Pink Floyd"), same("AC/DC"), Test::Empty], not: vec![same("a \"b\"; c")] }),
            ("size", Want::between(Some("10".into()), Some("20.5".into()))),
            ("size", Want::between(None, Some("20".into()))),
            ("title", Want::like(Fit::Start, "The wall")),
            ("title", Want::like(Fit::In, "wall")),
            ("made", Want::like(Fit::In, "last7days")),
            ("rating", Want::test(Test::Compare(Op::MoreOrSame, "3".into()))),
            ("done", Want { is: vec![], not: vec![same("yes")] }),
        ];
        for (k, w) in l {
            let s = w.text(k);
            assert_eq!(Want::read(&s), Some(vec![(k.to_string(), w)]), "{s}");
        }
        assert_eq!(Want::read("rock rating:>3"), None, "a word is more than a filter");
        assert_eq!(Want::read(""), Some(vec![]));
    }

    #[test]
    fn what_fits() {
        let now = Now::fixed("2026-11-18T14:30");
        let i = Item::new("song", "1", "Time", "music").info("rating", 4).info("genre", json!(["Rock", "Art"])).info("length", 413).info("made", "2026-11-16T10:00");
        let fits = |k: &str, w: Want, s: Shown| w.ready(&now).fits(&i, k, Some(&InfoKind::new(k, k, "", s)));
        assert!(fits("genre", Want::one_of(&["Pop", "Rock"]), Shown::Tags));
        assert!(!fits("genre", Want { is: vec![same("Rock")], not: vec![same("Art")] }, Shown::Tags));
        assert!(fits("rating", Want::test(Test::Compare(Op::MoreOrSame, "4".into())), Shown::Stars));
        assert!(!fits("other", Want::test(Test::Compare(Op::MoreOrSame, "1".into())), Shown::Stars));
        assert!(fits("other", Want::test(Test::Compare(Op::LessOrSame, "2".into())), Shown::Stars), "no stars are less than two");
        assert!(fits("length", Want::between(Some("400".into()), None), Shown::Duration));
        assert!(!fits("length", Want::between(None, Some("400".into())), Shown::Duration));
        assert!(fits("made", Want::like(Fit::In, "last7days"), Shown::Time) && !fits("made", Want::like(Fit::In, "today"), Shown::Time));
        assert!(fits("done", Want::like(Fit::In, "no"), Shown::Flag) && !fits("done", Want::like(Fit::In, "yes"), Shown::Flag));
        assert!(fits("nothing", Want::one_of(&[""]), Shown::Text) && !fits("genre", Want::one_of(&[""]), Shown::Tags));
        for w in PERIODS {
            let s = period(w.0);
            assert_eq!(s.say(&InfoKind::new("made", "Made", "", Shown::Time), &now), w.1);
            // The search knows all of these words.
            for part in w.0.split("..") {
                assert!(umodo_formats::value::Reading::new(part, &now).time.is_some(), "{part} is no time");
            }
            assert_eq!(Want::read(&s.text("made")), Some(vec![("made".into(), s)]), "{}", w.0);
        }
        assert!(fits("made", period("thisweek..now"), Shown::Time) && !fits("made", period("lastweek"), Shown::Time));
    }
}
