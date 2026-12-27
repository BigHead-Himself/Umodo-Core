//! The items must be the same on all devices that have the same logs, in whatever order these arrive.

use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use umodex::items::{Id, Items, Told, id_text, infos_json, new_id};
use umodex::log::Logs;
use umodo_formats::types::info::Act;

fn act(v: Value) -> Act {
    serde_json::from_value(v).unwrap()
}

/// All that can be seen of the items, in an order that doesn't depend on how they came in.
fn seen(i: &Items) -> Value {
    let mut l: Vec<(Id, Value)> = i
        .list
        .iter()
        .zip(0..)
        .map(|(x, n)| {
            let of = x.of.clone().unwrap_or_default();
            let mut paths: Vec<String> = of.paths.iter().map(|p| format!("{}: {} since {}", i.devices.name(p.device), p.path.1, p.since.time)).collect();
            paths.sort();
            let mut ties: Vec<String> = x.tied().map(|t| format!("{} {}", i.keys.name(t.0), id_text(t.1))).collect();
            ties.sort();
            let mut infos: Vec<(String, Value)> = infos_json(i, n).into_iter().map(|(k, v)| (umodo_formats::query::words::key_stem(&k), v)).collect();
            infos.sort_by(|a, b| a.0.cmp(&b.0));
            // Of one that is the same as another one, only that matters.
            if let Some(s) = x.same.1 {
                return (x.id, json!({"same": id_text(s)}));
            }
            (x.id, json!({"is": x.kind.1, "infos": infos, "there": x.is_there(), "paths": paths, "ties": ties, "ids": of.ids.iter().map(|i| &i.1).collect::<Vec<_>>(), "names": of.names, "size": of.size.1}))
        })
        .collect();
    l.sort_by_key(|x| x.0);
    json!(l.into_iter().map(|(id, v)| json!([id_text(id), v])).collect::<Vec<_>>())
}

/// Acts of three devices at random.
fn acts(rng: &mut fastrand::Rng, n: usize) -> Vec<(String, Act)> {
    let ids: Vec<String> = (0..6).map(|_| id_text(new_id(1_700_000_000_000_000))).collect();
    let mut t = 1_760_000_000_000_000i64;
    (0..n)
        .map(|_| {
            t += rng.i64(0..3);
            let device = *rng.choice(&["pc", "phone", "laptop"]).unwrap();
            let id = rng.choice(&ids).unwrap().clone();
            let val = |rng: &mut fastrand::Rng| match rng.u8(..5) {
                0 => json!(rng.u8(..5)),
                1 => json!(["a", "b"]),
                2 => json!({"value": rng.u8(..5), "by": "me"}),
                _ => json!(rng.choice(&["live", "1965", "jazz"]).unwrap()),
            };
            let key = *rng.choice(&["rating", "tag", "Birth Year", "birth-year"]).unwrap();
            let time = umodo_formats::time::utc_text(t);
            let mut v = json!({"time": time, "item": id});
            match rng.u8(..14) {
                0..=2 => v["set"] = json!({key: val(rng)}),
                3 | 4 => v["add"] = json!({key: val(rng)}),
                5 | 6 => v["drop"] = json!({key: if rng.u8(..4) == 0 { json!(true) } else { val(rng) }}),
                7 => v["gone"] = json!(true),
                8 => v["ties"] = json!({"parent": [rng.choice(&ids).unwrap()]}),
                9 => v["unties"] = json!({"parent": [rng.choice(&ids).unwrap()]}),
                10 => v["is"] = json!(rng.choice(&["song", "songs", "album"]).unwrap()),
                11 => v["same-as"] = json!(rng.choice(&ids).unwrap()),
                12 => v["same-as"] = json!(""),
                _ => {
                    v["of"] = match rng.u8(..4) {
                        0 => json!({"file": format!("C:/Music/{}/{}.flac", rng.u8(..3), rng.u8(..3)), "size": rng.u8(..9), "ids": [format!("ntfs:{}:{}", rng.u8(..2), rng.u8(..9))]}),
                        1 => json!({"names": [rng.choice(&["x", "y", "z"]).unwrap()]}),
                        _ => {
                            v = json!({"time": time, "moved": {"from": format!("C:/Music/{}", rng.u8(..3)), "to": format!("C:/Music/{}", rng.u8(..3))}});
                            return (device.to_string(), act(v));
                        }
                    }
                }
            }
            (device.to_string(), act(v))
        })
        .collect()
}

#[test]
fn the_order_does_not_matter() {
    let mut rng = fastrand::Rng::with_seed(5);
    for round in 0..300 {
        let n = rng.usize(1..60);
        let l = acts(&mut rng, n);
        let make = |l: &[(String, Act)]| {
            let (mut i, mut t) = (Items::default(), Told::default());
            l.iter().for_each(|(d, a)| i.act(a, d, &mut t).unwrap());
            seen(&i)
        };
        let right = make(&l);
        for _ in 0..6 {
            // Each device's own acts stay in order, but those of different devices come mixed, and some come twice.
            let mut queues: Vec<Vec<&(String, Act)>> = ["pc", "phone", "laptop"].iter().map(|d| l.iter().filter(|a| a.0 == *d).collect()).collect();
            let mut mixed = vec![];
            while queues.iter().any(|q| !q.is_empty()) {
                let q = rng.usize(..3);
                let k = rng.usize(..5).min(queues[q].len());
                let part: Vec<_> = queues[q].drain(..k).collect();
                if rng.bool() {
                    mixed.extend(part.iter().map(|x| (*x).clone()));
                }
                mixed.extend(part.iter().map(|x| (*x).clone()));
            }
            assert_eq!(make(&mixed), right, "round {round}");
        }
    }
}

#[test]
fn what_is_said() {
    let (mut i, mut t) = (Items::default(), Told::default());
    // Of two that are the same, the older one stays.
    let (a, b) = (id_text(new_id(1_000)), id_text(new_id(2_000)));
    let mut say = |v: Value| i.act(&act(v), "pc", &mut t).unwrap();
    say(json!({"time": "2026-01-01T00:00:01Z", "item": a, "is": "song", "set": {"rating": 4, "genre": ["jazz", "soul"]}}));
    say(json!({"time": "2026-01-01T00:00:02Z", "item": a, "add": {"genre": "blues"}, "drop": {"genre": "soul"}}));
    say(json!({"time": "2026-01-01T00:00:03Z", "item": b, "set": {"rating": {"value": 5, "by": "me"}, "city": "Rome"}, "ties": {"parent": [a]}}));
    // Older than what is known: only what nobody has said since counts.
    say(json!({"time": "2026-01-01T00:00:00Z", "item": a, "set": {"rating": 1, "year": 1965}}));
    let x = |i: &Items, id: &str| infos_json(i, i.by_id[&umodex::items::read_id(id).unwrap()]);
    assert_eq!(json!(x(&i, &a)), json!({"rating": 4, "genre": ["jazz", "blues"], "year": 1965}));
    // Two items turn out to be the same.
    let mut say = |v: Value| i.act(&act(v), "phone", &mut t).unwrap();
    say(json!({"time": "2026-01-01T00:00:04Z", "item": b, "same-as": a}));
    say(json!({"time": "2026-01-01T00:00:05Z", "item": b, "add": {"city": "Paris"}}));
    assert_eq!(json!(x(&i, &a)), json!({"rating": {"value": 5, "by": "me"}, "genre": ["jazz", "blues"], "year": 1965, "city": ["Rome", "Paris"]}));
    assert!(!i.list[i.by_id[&umodex::items::read_id(&b).unwrap()] as usize].is_there());
    // They weren't: each has its own again, also what was said meanwhile.
    let mut say = |v: Value| i.act(&act(v), "phone", &mut t).unwrap();
    say(json!({"time": "2026-01-01T00:00:06Z", "item": a, "add": {"genre": "gospel"}}));
    say(json!({"time": "2026-01-01T00:00:07Z", "item": b, "same-as": ""}));
    assert_eq!(json!(x(&i, &a)), json!({"rating": 4, "genre": ["jazz", "blues", "gospel"], "year": 1965}));
    assert_eq!(json!(x(&i, &b)), json!({"rating": {"value": 5, "by": "me"}, "city": ["Rome", "Paris"]}));
    assert!(i.list[i.by_id[&umodex::items::read_id(&b).unwrap()] as usize].is_there());
}

struct Dir(PathBuf);
impl Dir {
    fn new(name: &str) -> Dir {
        let d = std::env::var("LIVE_DIR").map(PathBuf::from).unwrap_or_else(|_| std::env::temp_dir()).join(format!("umodex-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        Dir(d)
    }
}
impl Drop for Dir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Two devices whose folders are copied to each other now and then, sometimes only half a file.
#[test]
fn two_devices() {
    let (one, two) = (Dir::new("one"), Dir::new("two"));
    let mut rng = fastrand::Rng::with_seed(8);
    let mut dev = [(Logs::new(&one.0, "pc"), Items::default()), (Logs::new(&two.0, "phone"), Items::default())];
    let ids: Vec<String> = (0..20).map(|_| id_text(new_id(5))).collect();
    let copy = |from: &Path, to: &Path, name: &str, part: f64| {
        for f in std::fs::read_dir(from.join(name)).into_iter().flatten().flatten() {
            let b = std::fs::read(f.path()).unwrap();
            std::fs::create_dir_all(to.join(name)).unwrap();
            std::fs::write(to.join(name).join(f.file_name()), &b[..(b.len() as f64 * part) as usize]).unwrap();
        }
    };
    for round in 0..41 {
        for d in &mut dev {
            let n = rng.usize(..5);
            let l: Vec<Act> = (0..n)
                .map(|_| {
                    act(json!({"time": "", "item": rng.choice(&ids).unwrap(), "set": {"rating": rng.u8(..5)}, "add": {"tag": [format!("t{}", rng.u8(..9))]}}))
                })
                .collect();
            d.0.say(l, &mut d.1).unwrap();
        }
        let part = if round % 3 == 0 { rng.f64() } else { 1.0 };
        copy(&one.0, &two.0, "pc", part);
        copy(&two.0, &one.0, "phone", part);
        for d in &mut dev {
            d.0.refresh(&mut d.1);
        }
        if part == 1.0 {
            assert_eq!(seen(&dev[0].1), seen(&dev[1].1), "round {round}");
        }
    }
    // The power goes while a line is written, and somebody writes nonsense into a log.
    let log = std::fs::read_dir(one.0.join("pc")).unwrap().flatten().next().unwrap().path();
    let mut text = std::fs::read(&log).unwrap();
    text.extend(b"what?\n{\"time\":\"2026-12-26T0");
    std::fs::write(&log, text).unwrap();
    let mut again = (Logs::new(&one.0, "pc"), Items::default());
    again.0.refresh(&mut again.1);
    assert_eq!(seen(&again.1), seen(&dev[0].1));
    assert_eq!(again.0.bad.len(), 1);
    again.0.say(vec![act(json!({"time": "", "item": ids[0], "set": {"rating": 9}}))], &mut again.1).unwrap();
    let mut last = (Logs::new(&one.0, "pc"), Items::default());
    last.0.refresh(&mut last.1);
    assert_eq!(seen(&last.1), seen(&again.1));
    assert_eq!(last.0.bad.len(), 2);
}

/// The clock of one device is wrong.
#[test]
fn clocks() {
    let c = umodex::log::Clock::default();
    let a = c.next();
    assert!(c.next() > a);
    c.saw(a + 3_600_000_000);
    assert!(c.next() > a + 3_600_000_000, "later than what it answers");
    c.saw(a + 400 * 86_400_000_000);
    assert!(c.next() < a + 2 * 86_400_000_000, "but not if another clock is wrong by a year");
}

/// A million acts, read at once.
#[test]
fn many() {
    use std::time::Instant;
    let d = Dir::new("many");
    let n = if cfg!(debug_assertions) { 100_000 } else { 1_000_000 };
    let mut rng = fastrand::Rng::with_seed(1);
    let ids: Vec<String> = (0..n / 4).map(|_| id_text(new_id(rng.i64(1..1_700_000_000_000_000)))).collect();
    let mut text = String::from("{\"umodo\":\"store/1\",\"device\":\"pc\"}\n");
    for k in 0..n {
        let id = &ids[k % ids.len()];
        let t = umodo_formats::time::utc_text(1_760_000_000_000_000 + k as i64);
        text += &match k * 4 / n {
            0 => format!(
                "{{\"time\":\"{t}\",\"by\":\"user\",\"item\":\"{id}\",\"is\":\"song\",\"set\":{{\"title\":\"Song {k}\"}},\"of\":{{\"file\":\"C:/Music/{}/{k}.flac\",\"size\":{k}}}}}\n",
                k % 1000
            ),
            1 => format!("{{\"time\":\"{t}\",\"by\":\"user\",\"item\":\"{id}\",\"set\":{{\"rating\":{}}}}}\n", k % 5),
            2 => format!("{{\"time\":\"{t}\",\"by\":\"app:curator\",\"item\":\"{id}\",\"add\":{{\"tag\":[\"t{}\",\"live\"]}}}}\n", k % 50),
            _ => format!("{{\"time\":\"{t}\",\"by\":\"user\",\"item\":\"{id}\",\"set\":{{\"genre\":[\"jazz\",\"soul\"],\"year\":{}}}}}\n", 1950 + k % 70),
        };
    }
    std::fs::create_dir_all(d.0.join("pc")).unwrap();
    std::fs::write(d.0.join("pc/2026-01.jsonl"), &text).unwrap();
    let (mut l, mut i) = (Logs::new(&d.0, "pc"), Items::default());
    let s = Instant::now();
    l.refresh(&mut i);
    println!("{n} acts about {} items ({} MB) read in {} ms; memory {:?} MB", i.list.len(), text.len() / 1_000_000, s.elapsed().as_millis(), {
        let m = seekore::sys::memory();
        (m.0 / 1_000_000, m.1 / 1_000_000)
    });
    assert_eq!(i.list.len(), ids.len());
    assert!(l.bad.is_empty(), "{:?}", &l.bad[..1]);
}
