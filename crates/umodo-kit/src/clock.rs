//! Moments (microseconds since 1970, UTC) as days and times of the day where the user is.

use jiff::civil::{Date, DateTime, Time};
use umodo_formats::time::Now;

/// A moment as people here write it.
pub fn local(t: i64, now: &Now) -> DateTime {
    now.zone.to_datetime(jiff::Timestamp::from_microsecond(t).unwrap_or_default())
}

pub fn micros(d: DateTime, now: &Now) -> i64 {
    // Where a clock is put forward or back, the moment that comes first.
    now.zone.to_ambiguous_timestamp(d).compatible().map_or(0, |t| t.as_microsecond())
}

pub fn day_of(t: i64, now: &Now) -> Date {
    local(t, now).date()
}

/// The first moment of a day.
pub fn day_start(d: Date, now: &Now) -> i64 {
    micros(d.to_datetime(Time::midnight()), now)
}

/// A time of a day, in milliseconds since midnight.
pub fn at_day(d: Date, ms: i64, now: &Now) -> i64 {
    let ms = ms.clamp(0, 86_400_000);
    if ms == 86_400_000 {
        return day_start(d.tomorrow().unwrap_or(d), now);
    }
    let t = Time::new((ms / 3_600_000) as i8, (ms / 60_000 % 60) as i8, (ms / 1000 % 60) as i8, (ms % 1000 * 1_000_000) as i32).unwrap_or_default();
    micros(d.to_datetime(t), now)
}

pub fn ms_of_day(t: i64, now: &Now) -> i64 {
    let l = local(t, now).time();
    l.hour() as i64 * 3_600_000 + l.minute() as i64 * 60_000 + l.second() as i64 * 1000 + l.millisecond() as i64
}
