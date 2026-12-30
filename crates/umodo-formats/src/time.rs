//! Times and durations, as Umodo's files write them and as people type them into the search.
//!
//! In files that people and AIs read, a time is a text in the order year, month, day (ISO 8601), as exact as it is
//! known: `2026`, `2026-07`, `2026-07-15`, `2026-07-15T10:30`, `2026-07-15T10:30:12.5+02:00`. In tracks, which hold
//! millions of them, it is a whole number: microseconds since 1970 in UTC, under the key `t`.
//!
//! A time stands for the whole stretch that it names: 2026-07 is all of July.

use jiff::civil::{Date, DateTime, Weekday};
use jiff::tz::TimeZone;
use jiff::{Timestamp, ToSpan};

/// Microseconds since 1970 in UTC.
pub type Micros = i64;

pub const SECOND: i64 = 1_000_000;
pub const MINUTE: i64 = 60 * SECOND;
pub const HOUR: i64 = 60 * MINUTE;
pub const DAY: i64 = 24 * HOUR;

/// From, and up to but not including.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Span {
    pub from: Micros,
    pub to: Micros,
}

impl Span {
    pub const ALWAYS: Span = Span { from: i64::MIN, to: i64::MAX };
    pub fn has(&self, t: Micros) -> bool {
        self.from <= t && t < self.to
    }
    /// Do the two have any moment in common?
    pub fn meets(&self, o: &Span) -> bool {
        self.from < o.to && o.from < self.to
    }
}

/// What the words for times are measured from.
#[derive(Clone, Debug)]
pub struct Now {
    pub at: Micros,
    pub zone: TimeZone,
    pub week_starts: Weekday,
}

/// The moment at which this program stands still, for demonstrations that look the same on every day.
static STILL: std::sync::RwLock<Option<Now>> = std::sync::RwLock::new(None);

/// From now on, [`Now::here`] is this moment. None: it goes with the clock.
pub fn stand_still(at: Option<Now>) {
    *STILL.write().unwrap_or_else(|e| e.into_inner()) = at;
}

impl Now {
    /// This moment, in this device's time zone.
    pub fn here() -> Now {
        if let Some(n) = &*STILL.read().unwrap_or_else(|e| e.into_inner()) {
            return n.clone();
        }
        Now { at: now(), zone: TimeZone::system(), week_starts: Weekday::Monday }
    }

    /// A fixed moment, for tests: `Now::fixed("2026-12-26T12:00:00Z")`.
    pub fn fixed(text: &str) -> Now {
        let at = Time::read(text).expect("a time").span(&TimeZone::UTC).from;
        Now { at, zone: TimeZone::UTC, week_starts: Weekday::Monday }
    }

    pub fn local(&self) -> DateTime {
        self.zone.to_datetime(stamp(self.at))
    }

    fn micros(&self, d: DateTime) -> Micros {
        micros(d, &self.zone)
    }
}

/// How far [`now`] is from the clock of this computer.
static AWAY: std::sync::atomic::AtomicI64 = std::sync::atomic::AtomicI64::new(0);

/// The time that is written into files: always the clock's, also while [`Now::here`] stands still.
pub fn now() -> Micros {
    clock() + AWAY.load(std::sync::atomic::Ordering::Relaxed)
}

fn clock() -> Micros {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_micros() as i64)
}

/// Writes as if it was this moment now, and goes on from there: for whoever makes up a past. None: the clock again.
pub fn pretend(at: Option<Micros>) {
    AWAY.store(at.map_or(0, |t| t - clock()), std::sync::atomic::Ordering::Relaxed);
}

fn stamp(t: Micros) -> Timestamp {
    Timestamp::from_microsecond(t).unwrap_or(if t < 0 { Timestamp::MIN } else { Timestamp::MAX })
}

fn micros(d: DateTime, zone: &TimeZone) -> Micros {
    // Where a clock is put forward or back, take the moment that comes first.
    zone.to_ambiguous_timestamp(d).compatible().map_or(i64::MAX, |t| t.as_microsecond())
}

/// A time as exact as it is known.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Time {
    pub at: DateTime,
    pub exact: Unit,
    /// Seconds east of UTC, if the text said it.
    pub offset: Option<i32>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Unit {
    Micro,
    Milli,
    Second,
    Minute,
    Hour,
    Day,
    Week,
    Month,
    Year,
}

impl Time {
    /// `2026`, `2026-07`, `2026-07-15`, `2026-07-15T10`, `…T10:30`, `…:12`, `….250001`, with `Z` or `+02:00` behind it.
    /// A space may stand for the T, a slash for the dashes, and 15.07.2026 is understood too.
    pub fn read(text: &str) -> Option<Time> {
        let t = text.trim();
        if t.len() < 4 || !t.is_ascii() {
            return None;
        }
        let (day, clock) = match t.find(['T', 't', ' ']) {
            Some(i) => (&t[..i], Some(&t[i + 1..])),
            None => (t, None),
        };
        let num = |s: &str, n: usize| -> Option<i64> { (s.len() == n && s.bytes().all(|b| b.is_ascii_digit())).then(|| s.parse().ok()).flatten() };
        let sep = if day.contains('/') {
            '/'
        } else if day.contains('.') {
            '.'
        } else {
            '-'
        };
        let mut p: Vec<&str> = day.split(sep).collect();
        if sep == '.' {
            // Only the form with the day first is written with dots.
            if p.len() != 3 {
                return None;
            }
            p.reverse();
        }
        let two = |s: &str| if s.len() == 1 { num(s, 1) } else { num(s, 2) };
        let year = num(p[0], 4)?;
        let month = p.get(1).map(|s| two(s)).unwrap_or(Some(1))?;
        let date = p.get(2).map(|s| two(s)).unwrap_or(Some(1))?;
        if p.len() > 3 {
            return None;
        }
        let d = Date::new(year as i16, month as i8, date as i8).ok()?;
        let mut unit = [Unit::Year, Unit::Month, Unit::Day][p.len() - 1];
        let Some(clock) = clock else {
            return Some(Time { at: d.at(0, 0, 0, 0), exact: unit, offset: None });
        };
        if p.len() != 3 {
            return None;
        }
        let clock = clock.trim();
        let (clock, offset) = match clock.find(['Z', 'z', '+', '-']) {
            None => (clock, None),
            Some(i) if clock[i..].eq_ignore_ascii_case("z") => (&clock[..i], Some(0)),
            Some(i) => {
                let o = clock[i + 1..].replace(':', "");
                let (h, m) = (num(o.get(..2)?, 2)?, if o.len() > 2 { num(o.get(2..)?, 2)? } else { 0 });
                let s = (h * 3600 + m * 60) as i32;
                (&clock[..i], Some(if clock.as_bytes()[i] == b'-' { -s } else { s }))
            }
        };
        let c: Vec<&str> = clock.trim().split(':').collect();
        let hour = two(c[0])?;
        unit = Unit::Hour;
        let minute = match c.get(1) {
            Some(s) => {
                unit = Unit::Minute;
                num(s, 2)?
            }
            None => 0,
        };
        let (mut second, mut nanos) = (0, 0);
        if let Some(s) = c.get(2) {
            let (whole, part) = s.split_once(['.', ',']).unwrap_or((s, ""));
            second = num(whole, 2)?;
            unit = Unit::Second;
            if !part.is_empty() {
                let six: String = part.chars().chain("000000".chars()).take(6).collect();
                nanos = num(&six, 6)? * 1000;
                unit = if part.len() <= 3 { Unit::Milli } else { Unit::Micro };
            }
        }
        if c.len() > 3 {
            return None;
        }
        // 24:00 is the end of the day, and a leap second the second before it.
        if hour == 24 && minute == 0 && second == 0 {
            return Some(Time { at: d.tomorrow().ok()?.at(0, 0, 0, 0), exact: unit, offset });
        }
        let at = d.at(0, 0, 0, 0).with().hour(hour as i8).minute(minute as i8).second(second.min(59) as i8).subsec_nanosecond(nanos as i32).build().ok()?;
        Some(Time { at, exact: unit, offset })
    }

    /// The whole stretch it names. `zone` counts where the text doesn't say its own.
    pub fn span(&self, zone: &TimeZone) -> Span {
        let end = after(self.at, self.exact);
        match self.offset {
            Some(o) => {
                let z = TimeZone::fixed(jiff::tz::Offset::from_seconds(o).unwrap_or(jiff::tz::Offset::UTC));
                Span { from: micros(self.at, &z), to: micros(end, &z) }
            }
            None => Span { from: micros(self.at, zone), to: micros(end, zone) },
        }
    }
}

impl Time {
    /// As it stands in files, no more exact than it is.
    pub fn say(&self) -> String {
        let d = self.at;
        let mut s = format!("{:04}", d.year());
        let mut more = |least: Unit, t: String| {
            if self.exact <= least {
                s += &t;
            }
        };
        more(Unit::Month, format!("-{:02}", d.month()));
        more(Unit::Week, format!("-{:02}", d.day()));
        more(Unit::Hour, format!("T{:02}", d.hour()));
        more(Unit::Minute, format!(":{:02}", d.minute()));
        more(Unit::Second, format!(":{:02}", d.second()));
        if self.exact < Unit::Second {
            let us = d.subsec_nanosecond() / 1000;
            more(Unit::Milli, if self.exact == Unit::Milli { format!(".{:03}", us / 1000) } else { format!(".{us:06}") });
        }
        match self.offset {
            Some(0) => s + "Z",
            Some(o) => s + &format!("{}{:02}:{:02}", if o < 0 { '-' } else { '+' }, o.abs() / 3600, o.abs() / 60 % 60),
            None => s,
        }
    }
}

/// The stretch of so many units that a moment lies in, by the calendar of the zone: its quarter, its week, its half
/// hour. Shorter ones begin anew with each day.
pub fn around(t: Micros, n: u32, unit: Unit, now: &Now) -> Option<(DateTime, DateTime)> {
    let d = now.zone.to_datetime(stamp(t));
    let n = i64::from(n.max(1));
    let floor = |x: i64| x.div_euclid(n) * n;
    let day = |days: i64| {
        let (y, m, d) = civil(days);
        Some(Date::new(i16::try_from(y).ok()?, m as i8, d as i8).ok()?.at(0, 0, 0, 0))
    };
    let days = day_number(d.year().into(), d.month().into(), d.day().into());
    let month = |m: i64| Some(Date::new(i16::try_from(m.div_euclid(12)).ok()?, m.rem_euclid(12) as i8 + 1, 1).ok()?.at(0, 0, 0, 0));
    match unit {
        Unit::Year => {
            let y = floor(d.year().into());
            Some((month(y * 12)?, month((y + n) * 12)?))
        }
        Unit::Month => {
            let m = floor(i64::from(d.year()) * 12 + i64::from(d.month()) - 1);
            Some((month(m)?, month(m + n)?))
        }
        Unit::Week => {
            // The first of these weeks began on the 5th of January 1970, if they begin on Mondays.
            let first = 4 + i64::from(now.week_starts.to_monday_zero_offset());
            let w = floor((days - first).div_euclid(7));
            Some((day(first + w * 7)?, day(first + (w + n) * 7)?))
        }
        Unit::Day => Some((day(floor(days))?, day(floor(days) + n)?)),
        _ => {
            let l = n * length(unit);
            let time = d.time();
            let us = i64::from(time.hour()) * HOUR
                + i64::from(time.minute()) * MINUTE
                + i64::from(time.second()) * SECOND
                + i64::from(time.subsec_nanosecond()) / 1000;
            let start = d.date().at(0, 0, 0, 0);
            if l >= DAY {
                let x = (days * DAY + us).div_euclid(l) * l;
                let at = |x: i64| Some(day(x.div_euclid(DAY))?.saturating_add(x.rem_euclid(DAY).microseconds()));
                return Some((at(x)?, at(x + l)?));
            }
            let x = us.div_euclid(l) * l;
            Some((start.saturating_add(x.microseconds()), start.saturating_add((x + l).min(DAY).microseconds())))
        }
    }
}

/// Days since 1970-01-01: the way back from [`civil`].
fn day_number(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y.rem_euclid(400);
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d - 1;
    era * 146_097 + yoe * 365 + yoe / 4 - yoe / 100 + doy - 719_468
}

fn after(d: DateTime, unit: Unit) -> DateTime {
    let step = match unit {
        Unit::Micro => 1.microsecond(),
        Unit::Milli => 1.millisecond(),
        Unit::Second => 1.second(),
        Unit::Minute => 1.minute(),
        Unit::Hour => 1.hour(),
        Unit::Day => 1.day(),
        Unit::Week => 1.week(),
        Unit::Month => 1.month(),
        Unit::Year => 1.year(),
    };
    d.saturating_add(step)
}

/// A moment as text in UTC, with as many digits as it needs: `2026-12-26T09:12:03.25Z`.
pub fn utc_text(t: Micros) -> String {
    let (days, rest) = (t.div_euclid(DAY), t.rem_euclid(DAY));
    let (y, m, d) = civil(days);
    let (h, min, s, us) = (rest / HOUR, rest / MINUTE % 60, rest / SECOND % 60, rest % SECOND);
    let mut out = format!("{y:04}-{m:02}-{d:02}T{h:02}:{min:02}:{s:02}");
    if us != 0 {
        out.push_str(format!(".{us:06}").trim_end_matches('0'));
    }
    out.push('Z');
    out
}

/// A time as text, in the signs that most programs know (Unicode's): yyyy, MM, MMMM, dd, EEEE, HH, mm, ss, a. What
/// stands in single quotes stays as it is.
pub fn format(t: Micros, how: &str, zone: &TimeZone) -> String {
    const MONTHS: [&str; 12] = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];
    const DAYS: [&str; 7] = ["Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday", "Sunday"];
    let Ok(ts) = Timestamp::from_microsecond(t) else { return String::new() };
    let d = zone.to_datetime(ts);
    let mut out = String::new();
    let mut rest = how;
    while let Some(c) = rest.chars().next() {
        if c == '\'' {
            // Two of them are one.
            let end = rest[1..].find('\'').map_or(rest.len(), |i| i + 1);
            out.push_str(if end == 1 { "'" } else { &rest[1..end] });
            rest = rest.get(end + 1..).unwrap_or("");
            continue;
        }
        let n = rest.chars().take_while(|x| *x == c).count();
        let two = |v: i64| if n >= 2 { format!("{v:02}") } else { v.to_string() };
        let short = |s: &str| if n >= 4 { s.to_string() } else { s[..3].to_string() };
        out.push_str(&match c {
            'y' if n == 2 => format!("{:02}", d.year().rem_euclid(100)),
            'y' => format!("{:04}", d.year()),
            'M' if n >= 3 => short(MONTHS[d.month() as usize - 1]),
            'M' => two(d.month().into()),
            'd' => two(d.day().into()),
            'E' => short(DAYS[d.weekday().to_monday_zero_offset() as usize]),
            'H' => two(d.hour().into()),
            'h' => two(((i64::from(d.hour()) + 11) % 12) + 1),
            'm' => two(d.minute().into()),
            's' => two(d.second().into()),
            'S' => format!("{:06}", d.subsec_nanosecond() / 1000)[..n.min(6)].to_string(),
            'a' => if d.hour() < 12 { "AM" } else { "PM" }.to_string(),
            c => c.to_string().repeat(n),
        });
        rest = &rest[n * c.len_utf8()..];
    }
    out
}

/// The day number since 1970-01-01 as year, month and day (Howard Hinnant's method).
pub fn civil(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (yoe + era * 400 + i64::from(m <= 2), m, d)
}

/// Reads what [`utc_text`] writes, fast: the logs hold hundreds of thousands of these. None for any other form.
pub fn read_utc(s: &str) -> Option<Micros> {
    let b = s.as_bytes();
    if b.len() < 20 || b[b.len() - 1] != b'Z' || b[4] != b'-' || b[7] != b'-' || b[10] != b'T' || b[13] != b':' || b[16] != b':' {
        return None;
    }
    let n = |r: std::ops::Range<usize>| -> Option<i64> { b[r].iter().try_fold(0i64, |a, c| c.is_ascii_digit().then(|| a * 10 + (c - b'0') as i64)) };
    let (y, m, d, h, min, sec) = (n(0..4)?, n(5..7)?, n(8..10)?, n(11..13)?, n(14..16)?, n(17..19)?);
    if !(1..=12).contains(&m) || !(1..=31).contains(&d) || h > 23 || min > 59 || sec > 60 {
        return None;
    }
    let mut us = 0;
    if b.len() > 20 {
        let part = 20..b.len() - 1;
        if b[19] != b'.' || part.len() > 6 || part.is_empty() {
            return None;
        }
        us = n(part.clone())? * 10i64.pow(6 - part.len() as u32);
    }
    Some(day_number(y, m, d) * DAY + h * HOUR + min * MINUTE + sec * SECOND + us)
}

/// `4d`, `1h30m`, `90 min`, `2 weeks`, `1.5h`, `PT1H30M`. In microseconds, with the smallest unit named.
/// `m` is minutes; months are `mo`, and count as 30 days, years as 365.
pub fn read_duration(text: &str) -> Option<(i64, Unit)> {
    let t = text.trim().to_ascii_lowercase();
    let mut rest = t.as_str();
    let iso = rest.starts_with('p');
    if iso {
        rest = &rest[1..];
    }
    let mut clock = !iso;
    let mut total = 0f64;
    let mut unit = None;
    while !rest.is_empty() {
        if iso && rest.starts_with('t') {
            clock = true;
            rest = &rest[1..];
            continue;
        }
        let n = rest.find(|c: char| !c.is_ascii_digit() && c != '.' && c != ',')?;
        let value: f64 = rest[..n].replace(',', ".").parse().ok()?;
        rest = rest[n..].trim_start();
        let w = rest.find(|c: char| !c.is_ascii_alphabetic() && c != 'µ').unwrap_or(rest.len());
        // In the ISO form letters follow each other without a digit only at the T.
        let w = if iso { w.min(1) } else { w };
        let u = match &rest[..w] {
            "y" | "yr" | "yrs" | "year" | "years" => Unit::Year,
            "m" if !clock => Unit::Month,
            "mo" | "mos" | "month" | "months" => Unit::Month,
            "w" | "wk" | "wks" | "week" | "weeks" => Unit::Week,
            "d" | "day" | "days" => Unit::Day,
            "h" | "hr" | "hrs" | "hour" | "hours" => Unit::Hour,
            "m" | "min" | "mins" | "minute" | "minutes" => Unit::Minute,
            "s" | "sec" | "secs" | "second" | "seconds" => Unit::Second,
            "ms" | "millisecond" | "milliseconds" => Unit::Milli,
            "us" | "µs" | "microsecond" | "microseconds" => Unit::Micro,
            _ => return None,
        };
        total += value * length(u) as f64;
        unit = Some(unit.map_or(u, |x: Unit| x.min(u)));
        rest = rest[w..].trim_start_matches([' ', ',']);
        rest = rest.strip_prefix("and ").unwrap_or(rest);
    }
    unit.map(|u| (total.round() as i64, u))
}

/// How long a unit is; months and years only roughly.
pub fn length(u: Unit) -> i64 {
    match u {
        Unit::Micro => 1,
        Unit::Milli => 1000,
        Unit::Second => SECOND,
        Unit::Minute => MINUTE,
        Unit::Hour => HOUR,
        Unit::Day => DAY,
        Unit::Week => 7 * DAY,
        Unit::Month => 30 * DAY,
        Unit::Year => 365 * DAY,
    }
}

/// `1h30m`, `4d`, `12.5s`, `250ms`.
pub fn duration_text(us: i64) -> String {
    if us == 0 {
        return "0s".into();
    }
    let mut out = String::new();
    let mut rest = us.unsigned_abs();
    if us < 0 {
        out.push('-');
    }
    for (u, w) in [(DAY, "d"), (HOUR, "h"), (MINUTE, "m")] {
        let n = rest / u as u64;
        if n > 0 {
            out.push_str(&format!("{n}{w}"));
            rest %= u as u64;
        }
    }
    if rest > 0 {
        if rest < 1000 {
            out.push_str(&format!("{rest}us"));
        } else if rest < SECOND as u64 && rest.is_multiple_of(1000) {
            out.push_str(&format!("{}ms", rest / 1000));
        } else {
            let s = format!("{}.{:06}", rest / SECOND as u64, rest % SECOND as u64);
            out.push_str(s.trim_end_matches('0').trim_end_matches('.'));
            out.push('s');
        }
    }
    out
}

/// A time as people type it in the search: everything [`Time::read`] knows, and words. Each word has one meaning:
///
/// * with a number it is counted back from now: `last7days`, `last2hours` (and `next3days`);
/// * without one it is a stretch of the calendar: `today`, `this-week`, `last-month` (the one before this one).
///
/// Names of days and months are the last such day or month that has begun: `monday`, `july`.
pub fn read_when(text: &str, now: &Now) -> Option<Span> {
    if let Some(t) = Time::read(text) {
        return Some(t.span(&now.zone));
    }
    let w: String = text.trim().to_ascii_lowercase().chars().filter(|c| !matches!(c, '-' | '_' | ' ')).collect();
    let local = now.local();
    let today = local.date().at(0, 0, 0, 0);
    let whole = |from: DateTime, unit: Unit| Some(Span { from: now.micros(from), to: now.micros(after(from, unit)) });
    match w.as_str() {
        "now" => return Some(Span { from: now.at, to: now.at + 1 }),
        "today" => return whole(today, Unit::Day),
        "yesterday" => return whole(today.saturating_sub(1.day()), Unit::Day),
        "tomorrow" => return whole(today.saturating_add(1.day()), Unit::Day),
        _ => {}
    }
    let (way, rest) = [("this", 0i64), ("current", 0), ("last", -1), ("past", -1), ("previous", -1), ("prev", -1), ("next", 1), ("coming", 1)]
        .iter()
        .find_map(|(p, n)| w.strip_prefix(p).map(|r| (*n, r)))
        .unwrap_or((2, w.as_str()));
    if way != 2 {
        if rest.starts_with(|c: char| c.is_ascii_digit()) {
            let (len, _) = read_duration(rest)?;
            return match way {
                -1 => Some(Span { from: back(now, rest, len), to: now.at }),
                1 => Some(Span { from: now.at, to: now.at + len }),
                _ => None,
            };
        }
        let unit = match rest.trim_end_matches('s') {
            "minute" | "min" => Unit::Minute,
            "hour" => Unit::Hour,
            "day" => Unit::Day,
            "week" => Unit::Week,
            "month" => Unit::Month,
            "year" => Unit::Year,
            _ => return None,
        };
        let this = match unit {
            Unit::Minute => local.with().second(0).subsec_nanosecond(0).build().ok()?,
            Unit::Hour => local.with().minute(0).second(0).subsec_nanosecond(0).build().ok()?,
            Unit::Day => today,
            Unit::Week => today.saturating_sub((today.weekday().since(now.week_starts) as i64).days()),
            Unit::Month => today.with().day(1).build().ok()?,
            _ => today.with().day(1).month(1).build().ok()?,
        };
        let step = |d: DateTime, n: i64| match unit {
            Unit::Minute => d.saturating_add(n.minutes()),
            Unit::Hour => d.saturating_add(n.hours()),
            Unit::Day => d.saturating_add(n.days()),
            Unit::Week => d.saturating_add(n.weeks()),
            Unit::Month => d.saturating_add(n.months()),
            _ => d.saturating_add(n.years()),
        };
        return whole(step(this, way), unit);
    }
    const DAYS: [&str; 7] = ["monday", "tuesday", "wednesday", "thursday", "friday", "saturday", "sunday"];
    const MONTHS: [&str; 12] = ["january", "february", "march", "april", "may", "june", "july", "august", "september", "october", "november", "december"];
    if let Some(d) = DAYS.iter().position(|d| w == *d || (w.len() == 3 && d.starts_with(&w))) {
        let back = (today.weekday().to_monday_zero_offset() as i64 - d as i64).rem_euclid(7);
        return whole(today.saturating_sub(back.days()), Unit::Day);
    }
    let name = w.trim_end_matches(|c: char| c.is_ascii_digit());
    if let Some(m) = MONTHS.iter().position(|m| name == *m || (name.len() == 3 && m.starts_with(name))) {
        let year = match w[name.len()..].parse::<i16>() {
            Ok(y) if y > 999 => y,
            Ok(_) => return None,
            Err(_) => local.year() - i16::from(m as i8 + 1 > local.month()),
        };
        return whole(Date::new(year, m as i8 + 1, 1).ok()?.at(0, 0, 0, 0), Unit::Month);
    }
    None
}

/// `len` back from now; months and years by the calendar, not by 30 days.
fn back(now: &Now, text: &str, len: i64) -> Micros {
    let n = text.trim_end_matches(|c: char| !c.is_ascii_digit());
    let unit = text[n.len()..].trim().trim_end_matches('s');
    if let Ok(k) = n.parse::<i64>() {
        match unit {
            "mo" | "month" => return now.micros(now.local().saturating_sub(k.months())),
            "y" | "yr" | "year" => return now.micros(now.local().saturating_sub(k.years())),
            _ => {}
        }
    }
    now.at - len
}

/// How long ago, as `7d`, `2h`: the moment that long before now.
pub fn read_age(text: &str, now: &Now) -> Option<Micros> {
    let (len, _) = read_duration(text)?;
    Some(back(now, text.trim(), len))
}

/// A moment in the device's own time, for people: `Sat 26 Dec 2026, 13:12`.
pub fn say(t: Micros, zone: &TimeZone) -> String {
    let d = zone.to_datetime(stamp(t));
    let clock = if d.hour() == 0 && d.minute() == 0 && d.second() == 0 {
        String::new()
    } else if d.second() == 0 {
        d.strftime(", %H:%M").to_string()
    } else {
        d.strftime(", %H:%M:%S").to_string()
    };
    format!("{}{clock}", d.strftime("%a %-d %b %Y"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn span(t: &str) -> String {
        let now = Now::fixed("2026-12-26T13:45:10Z"); // a Saturday
        read_when(t, &now)
            .map_or("-".into(), |s| format!("{} {}", utc_text(s.from).trim_end_matches("T00:00:00Z"), utc_text(s.to).trim_end_matches("T00:00:00Z")))
    }

    #[test]
    fn a_time_is_the_stretch_it_names() {
        for (t, want) in [
            ("2026", "2026-01-01 2027-01-01"),
            ("2026-02", "2026-02-01 2026-03-01"),
            ("2024-2-9", "2024-02-09 2024-02-10"),
            ("15.07.2026", "2026-07-15 2026-07-16"),
            ("2026/07/15", "2026-07-15 2026-07-16"),
            ("2026-07-15T10", "2026-07-15T10:00:00Z 2026-07-15T11:00:00Z"),
            ("2026-07-15 10:30", "2026-07-15T10:30:00Z 2026-07-15T10:31:00Z"),
            ("2026-07-15T10:30:12+02:00", "2026-07-15T08:30:12Z 2026-07-15T08:30:13Z"),
            ("2026-07-15T10:30:12.250001Z", "2026-07-15T10:30:12.250001Z 2026-07-15T10:30:12.250002Z"),
            ("today", "2026-12-26 2026-12-27"),
            ("yesterday", "2026-12-25 2026-12-26"),
            ("this-week", "2026-12-21 2026-12-28"),
            ("lastweek", "2026-12-14 2026-12-21"),
            ("next month", "2027-01-01 2027-02-01"),
            ("last-year", "2025-01-01 2026-01-01"),
            ("last7days", "2026-12-19T13:45:10Z 2026-12-26T13:45:10Z"),
            ("last-2-hours", "2026-12-26T11:45:10Z 2026-12-26T13:45:10Z"),
            ("last1month", "2026-11-26T13:45:10Z 2026-12-26T13:45:10Z"),
            ("monday", "2026-12-21 2026-12-22"),
            ("sat", "2026-12-26 2026-12-27"),
            ("july", "2026-07-01 2026-08-01"),
            ("july-2024", "2024-07-01 2024-08-01"),
        ] {
            assert_eq!(span(t), want, "{t}");
        }
        for t in ["", "abc", "2026-13", "2026-02-30", "26-1", "7/15/2026", "last", "lastdog", "1.2", "4.5", "2026-07T10"] {
            assert_eq!(span(t), "-", "{t}");
        }
    }

    #[test]
    fn a_week_can_start_on_sunday_and_days_can_have_23_hours() {
        let mut now = Now::fixed("2026-03-29T12:00:00Z");
        now.week_starts = Weekday::Sunday;
        assert_eq!(utc_text(read_when("this-week", &now).unwrap().from), "2026-03-29T00:00:00Z");
        if let Ok(z) = TimeZone::get("Europe/Lisbon") {
            now.zone = z;
            let d = read_when("today", &now).unwrap();
            assert_eq!((d.to - d.from) / HOUR, 23);
        }
    }

    #[test]
    fn durations() {
        for (t, us, text) in [
            ("4d", 4 * DAY, "4d"),
            ("4 days", 4 * DAY, "4d"),
            ("1h30m", 90 * MINUTE, "1h30m"),
            ("1.5h", 90 * MINUTE, "1h30m"),
            ("1 hour and 30 minutes", 90 * MINUTE, "1h30m"),
            ("PT1H30M", 90 * MINUTE, "1h30m"),
            ("P1M", 30 * DAY, "30d"),
            ("250ms", 250_000, "250ms"),
            ("12.5s", 12_500_000, "12.5s"),
            ("2w", 14 * DAY, "14d"),
        ] {
            assert_eq!(read_duration(t).map(|d| d.0), Some(us), "{t}");
            assert_eq!(duration_text(us), text);
            assert_eq!(read_duration(text).unwrap().0, us);
        }
        for t in ["", "4", "d", "4 dogs", "h4", "p"] {
            assert_eq!(read_duration(t), None, "{t}");
        }
    }

    #[test]
    fn utc_text_is_read_back() {
        let mut rng = fastrand::Rng::with_seed(1);
        for i in 0..20_000 {
            let u = [1, 1000, SECOND][i % 3];
            let t = if i < 3 { [0, -1, 1_798_276_323_250_001][i] } else { rng.i64(-60_000 * DAY..80_000 * DAY) / u * u };
            let text = utc_text(t);
            assert_eq!(read_utc(&text), Some(t), "{text}");
            assert_eq!(Time::read(&text).unwrap().span(&TimeZone::UTC).from, t, "{text}");
        }
        assert_eq!(utc_text(1_798_276_323_250_001), "2026-12-26T09:12:03.250001Z");
    }
}
