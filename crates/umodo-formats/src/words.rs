//! Moments, lengths of time, days and numbers as people read them.

const SECOND: f64 = 1e6;
const DAY: f64 = 86400.0 * SECOND;

/// Year, month and day of a day since 1970.
pub fn civil(days: i64) -> (i64, u32, u32) {
    let z = days + 719468;
    let era = z.div_euclid(146097);
    let doe = z.rem_euclid(146097);
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let (d, m) = ((doy - (153 * mp + 2) / 5 + 1) as u32, if mp < 10 { mp + 3 } else { mp - 9 } as u32);
    (yoe + era * 400 + i64::from(m <= 2), m, d)
}

/// The other way around.
pub fn days(y: i64, m: u32, d: u32) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y.rem_euclid(400);
    let mp = (m as i64 + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d as i64 - 1;
    era * 146097 + yoe * 365 + yoe / 4 - yoe / 100 + doy - 719468
}

pub const MONTHS: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];

pub const WEEKDAYS: [&str; 7] = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];

/// Monday is 0.
pub fn weekday(day: i64) -> usize {
    (day + 3).rem_euclid(7) as usize
}

/// "14:30", with seconds if they matter.
pub fn hour(us: f64, seconds: bool) -> String {
    let s = (us.rem_euclid(DAY) / SECOND).floor() as i64;
    if seconds { format!("{:02}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60) } else { format!("{:02}:{:02}", s / 3600, s / 60 % 60) }
}

/// "Wed Nov 18", with the time if it isn't midnight.
pub fn moment(us: f64) -> String {
    let d = (us / DAY).floor() as i64;
    let (y, m, day) = civil(d);
    let date = format!("{} {} {day}, {y}", WEEKDAYS[weekday(d)], MONTHS[m as usize - 1]);
    if us.rem_euclid(DAY) < 1.0 { date } else { format!("{date} {}", hour(us, us.rem_euclid(60.0 * SECOND) >= SECOND)) }
}

/// A number as short as the step between two marks allows: 1200000 is "1.2 M".
pub fn short(v: f64, step: f64) -> String {
    let (k, unit) = match v.abs().max(step) {
        x if x >= 1e9 => (1e9, " G"),
        x if x >= 1e6 => (1e6, " M"),
        x if x >= 1e4 => (1e3, " k"),
        _ => (1.0, ""),
    };
    let s = step / k;
    let digits = if s >= 1.0 && (v / k).fract().abs() < 1e-9 { 0 } else { (-s.max(1e-9).log10()).ceil().clamp(0.0, 6.0) as usize + usize::from(s < 1.0 && (s * 10f64.powi((-s.log10()).ceil() as i32)).fract() > 1e-6) };
    let t = format!("{:.digits$}", v / k);
    let t = if t.contains('.') { t.trim_end_matches('0').trim_end_matches('.').to_string() } else { t };
    format!("{}{unit}", if t == "-0" { "0".into() } else { t })
}

/// "1 h 20 min", from microseconds.
pub fn duration(us: f64) -> String {
    let s = (us / 1e6).round() as i64;
    match s {
        ..60 => format!("{s} s"),
        60..3600 => format!("{} min", s / 60),
        3600..86400 => if s / 60 % 60 == 0 { format!("{} h", s / 3600) } else { format!("{} h {} min", s / 3600, s / 60 % 60) },
        _ => { let h = s / 3600; if h % 24 == 0 { format!("{} d", h / 24) } else { format!("{} d {} h", h / 24, h % 24) } }
    }
}

/// The same with days of the calendar.
pub mod day {
    use jiff::ToSpan;
    use jiff::civil::{Date, Weekday};

    pub const MONTHS: [&str; 12] = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];

    pub const DAYS: [&str; 7] = ["Mo", "Tu", "We", "Th", "Fr", "Sa", "Su"];

    /// Milliseconds as "14:05" or "1:02:03".
    pub fn clock(ms: i64, hours: bool) -> String {
        let s = ms.abs() / 1000;
        let sign = if ms < 0 { "-" } else { "" };
        let (h, m, s) = (s / 3600, s / 60 % 60, s % 60);
        if hours && s == 0 { format!("{sign}{h:02}:{m:02}") } else if h > 0 { format!("{sign}{h}:{m:02}:{s:02}") } else { format!("{sign}{m}:{s:02}") }
    }

    /// "Today", "Friday", "January 5" or "January 5, 2025", whichever says enough.
    pub fn say(d: Date, today: Date) -> String {
        let far = days_between(today, d);
        match far {
            0 => "Today".into(),
            1 => "Tomorrow".into(),
            -1 => "Yesterday".into(),
            2..=6 => name(d.weekday()).into(),
            _ if d.year() == today.year() => format!("{} {}", MONTHS[d.month() as usize - 1], d.day()),
            _ => format!("{} {}, {}", MONTHS[d.month() as usize - 1], d.day(), d.year()),
        }
    }

    pub fn name(w: Weekday) -> &'static str {
        ["Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday", "Sunday"][w.to_monday_zero_offset() as usize]
    }

    /// How many days `b` is after `a`.
    pub fn days_between(a: Date, b: Date) -> i64 {
        a.until(b).map_or(0, |s| s.get_days() as i64)
    }

    pub fn add_days(d: Date, n: i64) -> Date {
        d.checked_add(n.days()).unwrap_or(d)
    }

    pub fn add_months(d: Date, n: i64) -> Date {
        d.checked_add(n.months()).unwrap_or(d)
    }

    /// The Monday of a day's week.
    pub fn monday(d: Date) -> Date {
        add_days(d, -(d.weekday().to_monday_zero_offset() as i64))
    }
}

/// A number as it is written: no more digits than the step has, and no zeros at the end.
pub fn number(v: f64, step: f64) -> String {
    let digits = digits(step);
    let s = format!("{v:.digits$}");
    if s.contains('.') { s.trim_end_matches('0').trim_end_matches('.').to_string() } else if s == "-0" { "0".into() } else { s }
}

/// How many digits after the point a step like this needs.
pub fn digits(step: f64) -> usize {
    (0..9).find(|d| { let x = step.abs() * 10f64.powi(*d); (x - x.round()).abs() < 1e-6 && x.round() >= 1.0 }).unwrap_or(4) as usize
}
