//! The days of somebody who makes a film and a book: what was in front on the computer, what was planned, eaten and lifted.
//! Written as trakore and Umodex write it, so that their apps show what they would show after a year.

use crate::{Chance, DAY, HOUR, MINUTE};
use serde_json::{Map, Value, json};
use std::path::Path;
use trakore::{Rec, Tracks};
use umodo_formats::time::{read_utc, utc_text};
use umodo_formats::types::common::Head;
use umodo_formats::types::track::{Shape, TrackHead};

pub const DEVICE: &str = "studio-pc";
const SECOND: i64 = 1_000_000;

/// Program, title, document or site, and how often.
type Seen = (&'static str, &'static str, &'static str, f64);

/// A project, its tasks, and what is open while somebody works on them.
struct Work {
    project: &'static str,
    icon: &'static str,
    hue: f32,
    tasks: &'static [&'static str],
    seen: &'static [Seen],
}

const WORK: &[Work] = &[
    Work { project: "Harbor Lights", icon: "clapperboard", hue: 205.0, tasks: &["Edit", "Sound", "Titles", "Lighthouse shot", "Script"], seen: &[
        ("Premiere Pro", "Harbor Lights - cut 3.prproj", "studio/Harbor Lights/Edit/cut 3.prproj", 6.0),
        ("After Effects", "titles.aep", "studio/Harbor Lights/Edit/titles.aep", 2.0),
        ("Blender", "lighthouse.blend", "studio/Harbor Lights/3D/lighthouse.blend", 3.0),
        ("Audition", "horn, far away.sesx", "studio/Harbor Lights/Sound/horn, far away.sesx", 1.6),
        ("Umodo", "Harbor Lights - Canvas", "", 1.8),
        ("Chrome", "Tide tables for November - Harbor authority", "harbor.example.org", 0.8),
        ("Chrome", "Film permits: what you need", "city.example.org", 0.4),
        ("Umodo", "harbor-lights draft 4.md", "studio/Harbor Lights/Script/harbor-lights draft 4.md", 1.1),
    ] },
    Work { project: "Field Guide", icon: "book-open", hue: 135.0, tasks: &["Plates", "Text", "Layout"], seen: &[
        ("Photoshop", "fern plate.psd", "studio/Field Guide/Plates/fern plate.psd", 4.0),
        ("Photoshop", "foxglove.psd", "studio/Field Guide/Plates/foxglove.psd", 2.6),
        ("Umodo", "3 Meadow.md", "studio/Field Guide/Text/3 Meadow.md", 3.0),
        ("Excel", "plates.xlsx", "studio/Field Guide/plates.xlsx", 1.2),
        ("Chrome", "Digitalis purpurea - Flora of the islands", "flora.example.org", 1.4),
    ] },
    Work { project: "Kiln & Co", icon: "store", hue: 28.0, tasks: &["Photos", "Invoices", "Shop"], seen: &[
        ("Excel", "Invoices 2026.xlsx", "studio/Kiln & Co/Invoices 2026.xlsx", 2.0),
        ("Photoshop", "ash bowl.psd", "studio/Kiln & Co/Photos/ash bowl.psd", 1.6),
        ("Chrome", "Orders - Kiln & Co", "shop.example.com", 2.0),
    ] },
];

/// What comes in between.
const BETWEEN: &[Seen] = &[
    ("Mail", "Inbox", "", 3.0),
    ("Windows Explorer", "Downloads", "", 1.6),
    ("Chrome", "Search", "search.example.com", 1.8),
    ("Umodo", "Launcher", "", 0.8),
    ("Terminal", "PowerShell", "", 0.5),
];
const EVENING: &[Seen] = &[
    ("VLC", "The Lighthouse Keepers (1974).mkv", "studio/Films/The Lighthouse Keepers (1974).mkv", 2.0),
    ("Chrome", "Forum: small boats", "boats.example.org", 1.0),
    ("Chrome", "News", "news.example.com", 1.4),
];
const SONGS: &[(&str, &str, i64)] = &[("Low Tide", "The Paper Boats", 214), ("Rope and Salt", "The Paper Boats", 251), ("Harbor Wall", "The Paper Boats", 198), ("Seedlings", "Ida Fenn", 176), ("Moth", "Ida Fenn", 233), ("Night Garden", "Ida Fenn", 305)];

fn pick<'a>(c: &mut Chance, l: &'a [Seen]) -> &'a Seen {
    let mut at = c.next() * l.iter().map(|s| s.3).sum::<f64>();
    for s in l {
        at -= s.3;
        if at <= 0.0 {
            return s;
        }
    }
    &l[0]
}

/// One day, from midnight to midnight.
struct Today {
    start: i64,
    now: i64,
    /// 0 is Monday.
    week: i64,
    /// How many days ago.
    ago: i64,
}

pub fn tracks(folder: &Path, now: i64, [sets, batteries, meals]: [Vec<Rec>; 3]) -> Result<(), String> {
    let t = Tracks::open(folder, DEVICE);
    let phone = Tracks::open(folder, "phone");
    let mut c = Chance::new(2026);
    let midnight = now - now.rem_euclid(DAY);
    let (mut focus, mut active, mut keys, mut by_hand, mut songs) = (vec![], vec![], vec![], vec![], vec![]);
    let (mut steps, mut sleep, mut heart, mut weight, mut pocket) = (vec![], vec![], vec![], vec![], vec![]);
    let days = (now - read_utc("2026-01-05T00:00:00Z").unwrap()) / DAY;
    let mut slept = vec![];
    for ago in (0..=days).rev() {
        let d = Today { start: midnight - ago * DAY, now, week: (2 - ago).rem_euclid(7), ago };
        day(&mut c, &d, &mut focus, &mut active, &mut keys, &mut by_hand);
        if ago < 16 && d.week < 5 {
            // Music while working.
            let mut at = d.start + 10 * HOUR + c.whole(0, 50) * MINUTE;
            for _ in 0..c.whole(4, 14) {
                let s = c.of(SONGS);
                if at + s.2 * SECOND > now {
                    break;
                }
                songs.push(Rec::new(at, 0, json!({"title": s.0, "artist": s.1})));
                at += s.2 * SECOND;
            }
            songs.push(Rec::new(at.min(now - MINUTE), 0, Value::Null));
        }
        if ago < 75 {
            for h in 7..23 {
                let at = d.start + h * HOUR;
                if at + HOUR < now {
                    let walk = if h == 8 || h == 13 || h == 18 { 1400.0 } else if d.week >= 5 { 520.0 } else { 190.0 };
                    steps.push(Rec::new(at, HOUR, json!((walk * c.between(0.3, 1.9)) as i64)));
                }
            }
            let bed = d.start - HOUR + c.whole(-30, 55) * MINUTE + if d.week >= 5 { 35 * MINUTE } else { 0 };
            let long = (c.between(6.3, 8.2) * HOUR as f64) as i64;
            sleep.push(Rec::new(bed, long, json!({"deep": (c.between(0.14, 0.24) * 100.0).round() / 100.0})));
            slept.push((bed + long, long));
        }
        if ago < 9 {
            let mut h: f64 = 62.0;
            for n in 0..(24 * 12) {
                let at = d.start + n * 5 * MINUTE;
                if at < now {
                    let hour = n / 12;
                    let calm = if !(7..23).contains(&hour) { 54.0 } else if (17..19).contains(&hour) && d.week % 2 == 0 { 118.0 } else { 71.0 };
                    h += (calm - h) * 0.25 + c.between(-4.0, 4.0);
                    heart.push(Rec::new(at, 0, json!(h.round() as i64)));
                }
            }
        }
        if ago < 150 && (c.next() < 0.86 || ago < 2) {
            let at = d.start + 7 * HOUR + c.whole(5, 50) * MINUTE;
            // From 82.4 down to 78.
            let w = 78.0 + 4.4 * (ago as f64 / 150.0) + c.between(-0.45, 0.45);
            weight.push(Rec::new(at, 0, json!((w * 10.0).round() / 10.0)).by("user"));
        }
        if ago < 40 {
            for (h, app, title) in [(7, "Messages", "Mara"), (12, "Maps", "Harbor"), (19, "Podcasts", "Small boats, episode 41"), (22, "Reader", "The Outermost House")] {
                let at = d.start + h * HOUR + c.whole(20, 50) * MINUTE;
                if at + 20 * MINUTE < now && c.next() < 0.75 {
                    pocket.push(Rec::new(at, 0, json!({"app": app, "title": title})));
                    pocket.push(Rec::new(at + c.whole(3, 19) * MINUTE, 0, Value::Null));
                }
            }
        }
    }
    let hand = |title: &str, icon: &str, shape: Shape| TrackHead { head: Head { title: Some(title.into()), icon: Some(icon.into()), ..Default::default() }, shape: Some(shape), ..Default::default() };
    t.import("core", "app.focus", focus, None)?;
    t.import("core", "device.active", active, None)?;
    t.import("core", "input.activity", keys, None)?;
    t.import("core", "media.play", songs, None)?;
    t.import("tracker", "tracker.project", by_hand, None)?;
    t.import("mofoods", "body.weight", weight, None)?;
    t.import("mofoods", "food.meal", meals, None)?;
    t.import("training", "training.set", sets, None)?;
    t.import("training", "training.battery", batteries, None)?;
    let mood = slept.iter().rev().take(20).map(|(up, long)| Rec::new(up + 12 * MINUTE, 0, json!({"title": format!("Slept {}", if *long > 7 * HOUR + 20 * MINUTE { "well" } else if *long > 6 * HOUR + 50 * MINUTE { "all right" } else { "badly" }), "rating": (*long / (HOUR + 30 * MINUTE)).clamp(1, 5)})).by("user")).filter(|r| r.t < now).collect();
    t.import("tracker", "by-hand.how-did-i-sleep", mood, Some(&hand("How did I sleep", "bed", Shape::Event)))?;
    let out: Vec<Rec> = [(9, 5, 11, 2.5, "Scouting the pier"), (6, 9, 30, 1.2, "Boat ride with Otto"), (4, 15, 10, 2.0, "Recording the horn"), (2, 6, 40, 1.6, "Sunrise shoot"), (0, 8, 10, 0.6, "Walk along the quay")].iter().map(|(ago, h, m, long, title)| Rec::new(midnight - ago * DAY + h * HOUR + m * MINUTE, (long * HOUR as f64) as i64, json!({"title": title})).by("user")).collect();
    t.import("tracker", "by-hand.outside", out, Some(&hand("Outside", "trees", Shape::Span)))?;
    phone.import("core", "app.focus", pocket, None)?;
    phone.import("health", "body.steps", steps, None)?;
    phone.import("health", "body.sleep", sleep, None)?;
    phone.import("health", "body.heart-rate", heart, None)?;
    t.look();
    t.tidy(now)?;
    phone.tidy(now)
}

fn day(c: &mut Chance, d: &Today, focus: &mut Vec<Rec>, active: &mut Vec<Rec>, keys: &mut Vec<Rec>, by_hand: &mut Vec<Rec>) {
    let work = d.week < 5 && !(200..215).contains(&d.ago);
    let mut blocks: Vec<(i64, i64, Option<usize>)> = vec![];
    let minute = |h: f64| d.start + (h * 60.0) as i64 * MINUTE;
    if work || c.next() < 0.3 {
        let mut at = minute(if work { c.between(8.6, 9.3) } else { c.between(10.0, 11.5) });
        let end = minute(if work { c.between(17.6, 19.1) } else { c.between(12.5, 15.0) });
        let lunch = minute(c.between(12.6, 13.2));
        let mut ate = false;
        while at < end {
            if !ate && at >= lunch {
                at += c.whole(38, 72) * MINUTE;
                ate = true;
                continue;
            }
            let k = c.next();
            // The film takes most of the time this autumn, the book took it before.
            let film = if d.ago < 90 { 0.6 } else { 0.25 };
            let w = if k < film { 0 } else if k < 0.88 { 1 } else { 2 };
            let long = c.whole(34, 105) * MINUTE;
            let long = if ate { long } else { long.min(lunch - at + 8 * MINUTE).max(12 * MINUTE) };
            blocks.push((at, at + long, Some(w)));
            at += long + c.whole(4, 16) * MINUTE;
        }
    }
    if c.next() < 0.36 {
        let at = minute(c.between(19.8, 21.2));
        blocks.push((at, at + c.whole(25, 110) * MINUTE, None));
    }
    let few = d.ago > 70;
    for (from, to, w) in blocks {
        let mut at = from + c.whole(0, 50) * SECOND;
        if at >= d.now {
            break;
        }
        active.push(Rec::new(at, 0, json!(true)));
        let mut last = "";
        while at < to && at < d.now {
            let between = w.is_some() && c.next() < 0.3;
            let s = pick(c, if between { BETWEEN } else { w.map_or(EVENING, |w| WORK[w].seen) });
            let long = if between { c.between(0.4, 4.0) } else if w.is_none() { c.between(8.0, 60.0) } else { c.between(3.0, if few { 34.0 } else { 19.0 }) };
            let end = (at + (long * MINUTE as f64) as i64).min(to);
            if s.1 != last {
                let mut v = json!({"app": s.0, "title": s.1});
                if s.2.starts_with("studio/") {
                    v["document"] = json!(s.2);
                } else if !s.2.is_empty() {
                    v["site"] = json!(s.2);
                }
                focus.push(Rec::new(at, 0, v));
                last = s.1;
            }
            if d.ago < 21 {
                let mut m = at - at.rem_euclid(MINUTE) + MINUTE;
                while m < end && m < d.now {
                    if w.is_some() && c.next() < 0.85 {
                        let types = s.0 == "Umodo" || s.0 == "Mail";
                        keys.push(Rec::new(m, MINUTE, json!({"keys": c.whole(2, if types { 210 } else { 46 }), "clicks": c.whole(0, if types { 9 } else { 38 })})));
                    }
                    m += MINUTE;
                }
            }
            at = end;
        }
        let end = to.min(d.now);
        if to < d.now {
            focus.push(Rec::new(end, 0, Value::Null));
            active.push(Rec::new(end, 0, json!(false)));
        }
        // Some of it was said by hand. Today and yesterday are still to be reviewed.
        if let Some(w) = w.filter(|_| d.ago < 30 && d.ago > 1 && c.next() < 0.22) {
            let t = c.of(WORK[w].tasks);
            by_hand.push(Rec::new(from, end - from, json!({"project": WORK[w].project, "task": t})).by("user"));
        }
    }
    if d.ago == 0 {
        by_hand.push(Rec::new(minute(9.2), 42 * MINUTE, json!({"project": "Harbor Lights", "task": "Edit", "rating": 4, "comment": "The boats leave a little later now, and the horn comes before them."})).by("user"));
    }
}

/// Things that aren't files.
pub struct Log {
    lines: Vec<String>,
    at: i64,
    c: Chance,
}

impl Log {
    fn new(at: i64) -> Log {
        Log { lines: vec![json!({"umodo": "store/1", "device": DEVICE}).to_string()], at, c: Chance::new(77) }
    }

    /// Says that there is a thing of this kind. The answer is its id, the same every time.
    pub fn thing(&mut self, kind: &str, infos: Value) -> String {
        self.at += 1_000_003;
        let r = |c: &mut Chance, n: u32| (c.next() * (1u64 << n) as f64) as u64;
        let ms = (self.at / 1000) as u64;
        let id = format!("{:08x}-{:04x}-7{:03x}-{:04x}-{:012x}", ms >> 16, ms & 0xffff, r(&mut self.c, 12), 0x8000 | r(&mut self.c, 14), r(&mut self.c, 48));
        let set: Map<String, Value> = infos.as_object().cloned().unwrap_or_default();
        self.lines.push(json!({"time": utc_text(self.at), "by": "user", "item": id, "is": kind, "set": set}).to_string());
        id
    }
}

/// The answer: what was done and eaten with them.
pub fn items(folder: &Path, now: i64) -> Result<[Vec<Rec>; 3], String> {
    let mut l = Log::new(now - 10 * DAY);
    for w in WORK {
        l.thing("project", json!({"title": w.project, "icon": w.icon, "hue": w.hue}));
        for t in w.tasks {
            l.thing("task", json!({"title": t, "project": w.project}));
        }
    }
    l.thing("project", json!({"title": "House and garden", "icon": "house", "hue": 320.0}));
    events(&mut l, now);
    let done = crate::body::things(&mut l, now);
    let p = folder.join(DEVICE);
    std::fs::create_dir_all(&p).map_err(|e| e.to_string())?;
    std::fs::write(p.join("2026-11.jsonl"), l.lines.join("\n") + "\n").map_err(|e| e.to_string())?;
    Ok(done)
}

fn events(l: &mut Log, now: i64) {
    let work = l.thing("calendar", json!({"title": "Film", "hue": 205.0}));
    let own = l.thing("calendar", json!({"title": "Own", "hue": 135.0}));
    let friends = l.thing("calendar", json!({"title": "Friends", "hue": 28.0}));
    let days = l.thing("calendar", json!({"title": "Holidays", "hue": 285.0, "from": "holidays.ics"}));
    let midnight = now - now.rem_euclid(DAY);
    let at = |d: i64, h: f64| utc_text(midnight + d * DAY + (h * 60.0) as i64 * MINUTE);
    let day = |d: i64| utc_text(midnight + d * DAY)[..10].to_string();
    let mut one = |calendar: &str, title: &str, d: i64, h: f64, long: f64, more: Value| {
        let mut m = json!({"title": title, "calendar": calendar, "start": at(d, h), "end": at(d, h + long)});
        for (k, v) in more.as_object().into_iter().flatten() {
            m[k] = v.clone();
        }
        l.thing("event", m);
    };
    let no = Value::Null;
    // Again and again. 2026-11-18 is a Wednesday.
    one(&work, "Morning round", -44, 9.0, 0.25, json!({"repeats": "weekday", "people": ["Mara", "Otto"]}));
    one(&work, "Rough cut with Mara", -41, 14.0, 1.5, json!({"repeats": "week", "people": ["Mara"], "place": "Cutting room"}));
    one(&own, "Swimming", -43, 7.0, 1.0, json!({"repeats": "week", "place": "Harbor pool"}));
    one(&own, "Training", -44, 17.5, 1.25, json!({"repeats": "week"}));
    one(&own, "Training", -40, 17.5, 1.25, json!({"repeats": "week"}));
    one(&friends, "Choir", -41, 19.5, 2.0, json!({"repeats": "week", "place": "St. Brendan's"}));
    one(&own, "Pay the rent", -17, 9.0, 0.25, json!({"repeats": "month", "shows": "free", "reminders": [0]}));
    // The days around today.
    one(&work, "Sunrise shoot at the pier", -2, 6.5, 1.75, json!({"place": "West pier", "people": ["Otto"], "notes": "Low tide at 6:52. Take the long lens."}));
    one(&work, "Lens rental comes", -2, 11.0, 0.5, no.clone());
    one(&work, "Color test", -1, 10.0, 2.0, json!({"place": "Cutting room"}));
    one(&own, "Dentist", -1, 15.5, 0.75, json!({"place": "Quay 4", "reminders": [30]}));
    one(&work, "Sound check: horn", 0, 10.5, 1.0, json!({"people": ["Mara"], "place": "Studio"}));
    one(&work, "Call with the printer", 0, 13.5, 0.5, json!({"notes": "Paper for the *Field Guide*:\n\n- 150 g, uncoated\n- samples by Friday"}));
    one(&work, "Grading, first half", 0, 15.0, 2.0, json!({"people": ["Mara"], "reminders": [15]}));
    one(&friends, "Dinner at Otto's", 0, 19.0, 3.0, json!({"place": "Rope Walk 11", "reminders": [60]}));
    one(&work, "Titles: last changes", 1, 9.5, 2.5, no.clone());
    one(&work, "Lunch with the distributor", 1, 12.5, 1.5, json!({"place": "The Old Net", "shows": "tentative", "people": ["Mara", "Jonas Vik"]}));
    one(&own, "Haircut", 1, 16.0, 0.5, no.clone());
    one(&work, "Screening for friends", 2, 18.0, 2.5, json!({"place": "Studio", "people": ["Mara", "Otto", "Ida Fenn"], "tag": ["film"]}));
    one(&work, "Field Guide: proof 4", 2, 10.0, 1.5, no.clone());
    one(&own, "Flea market", 3, 9.0, 3.0, json!({"shows": "tentative"}));
    one(&friends, "Boat trip", 4, 11.0, 5.0, json!({"place": "Marina", "people": ["Otto", "Ida Fenn"]}));
    one(&work, "Mix, day 1", 5, 10.0, 7.0, json!({"place": "Sound studio Nord"}));
    one(&work, "Mix, day 2", 6, 10.0, 7.0, json!({"place": "Sound studio Nord"}));
    one(&work, "Festival entry is due", 12, 12.0, 0.25, json!({"reminders": [1440, 60], "tag": ["film"]}));
    one(&own, "Book fair", 16, 10.0, 6.0, no.clone());
    for (n, (d, title)) in [(-12, "Lens service"), (-9, "Meeting: poster"), (-8, "Script reading"), (-6, "Interview with the keeper"), (-5, "Pick up prints"), (8, "Poster goes to print"), (9, "Studio cleaning"), (19, "Premiere: seating"), (22, "Year in review"), (-20, "Location scouting"), (-15, "Casting: the boy"), (-26, "Budget with Mara"), (26, "Shop: last orders")].iter().enumerate() {
        one(if n % 4 == 3 { &own } else { &work }, title, *d, 9.5 + (n % 5) as f64 * 1.5, 1.0 + (n % 3) as f64 * 0.5, no.clone());
    }
    // Whole days.
    for (c, title, a, b, more) in [(&own, "Mother's birthday", 2, 2, json!({"repeats": "year", "reminders": [1440]})), (&friends, "Ida is here", 1, 4, json!({"shows": "free"})), (&days, "Day of Prayer", 0, 0, json!({"shows": "free"})), (&days, "First Advent", 11, 11, json!({"shows": "free"})), (&own, "Lisbon", 28, 33, json!({"place": "Lisbon"})), (&work, "Shooting", -30, -27, no.clone())] {
        let mut m = json!({"title": title, "calendar": c, "start": day(a), "end": day(b), "all-day": true});
        for (k, v) in more.as_object().into_iter().flatten() {
            m[k] = v.clone();
        }
        l.thing("event", m);
    }
}

/// How an app was set up: the rules of Tracker, and what the lanes show.
pub fn settings() -> Vec<(&'static str, &'static str, Value)> {
    let rule = |at: &str, has: &str, project: &str, task: &str| json!({"where": at, "has": has, "project": project, "task": task});
    vec![("tracker", "rules", json!([
        rule("folder", "studio/Harbor Lights/Edit", "Harbor Lights", "Edit"),
        rule("folder", "studio/Harbor Lights/3D", "Harbor Lights", "Lighthouse shot"),
        rule("folder", "studio/Harbor Lights", "Harbor Lights", ""),
        rule("title", "Harbor Lights", "Harbor Lights", ""),
        rule("folder", "studio/Field Guide/Plates", "Field Guide", "Plates"),
        rule("folder", "studio/Field Guide", "Field Guide", ""),
        rule("site", "flora.example.org", "Field Guide", "Text"),
        rule("folder", "studio/Kiln & Co", "Kiln & Co", ""),
    ])),
    ("mofoods", "goals", json!([
        {"nutrient": "energy", "least": 1900, "most": 2250},
        {"nutrient": "protein", "least": 125},
        {"nutrient": "carb", "most": 260},
        {"nutrient": "lipid", "least": 50, "most": 80},
        {"nutrient": "fiber", "least": 30},
        {"nutrient": "salt", "most": 6},
        {"nutrient": "calcium", "least": 1.0},
        {"nutrient": "magnesium", "least": 0.35},
        {"nutrient": "vitamin-c", "least": 0.095},
        {"nutrient": "vitamin-d", "least": 0.00002},
    ])),
    ("mofoods", "wanted", json!(76.5))]
}
