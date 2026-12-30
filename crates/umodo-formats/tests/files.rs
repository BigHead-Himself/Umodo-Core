//! The examples in `formats/examples`, and what happens to files on their way through Umodo.

use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use umodo_formats::doc::{Access, File, Format, Lines, NotRead};
use umodo_formats::registry::{self, TYPES};
use umodo_formats::types::common::{Head, Thing};
use umodo_formats::types::{doo::Keys, menu::Menu, metal::Layout, text::Stak};
use umodo_formats::{docs, json as j, schema};

/// The folder `formats` of the repository. On another device, `UMODO_FORMATS` says where a copy of it lies.
fn formats() -> PathBuf {
    std::env::var_os("UMODO_FORMATS").map_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("../../formats"), PathBuf::from)
}

fn examples() -> Vec<(String, String)> {
    let mut v: Vec<(String, String)> = std::fs::read_dir(formats().join("examples"))
        .unwrap()
        .flatten()
        .map(|e| (e.file_name().to_string_lossy().into_owned(), std::fs::read_to_string(e.path()).unwrap()))
        .collect();
    v.sort();
    v
}

#[test]
fn every_type_has_an_example_without_faults() {
    let all = examples();
    for t in TYPES {
        assert!(all.iter().any(|(_, x)| registry::by_text(x).is_some_and(|y| y.name == t.name)), "no example of {}", t.name);
    }
    for (name, text) in &all {
        let r = registry::check(text, None);
        assert!(r.problems.is_empty(), "{name}: {:#?}", r.problems);
        assert_eq!(registry::tidy(text, None).unwrap(), *text, "{name} isn't written as Umodo would");
        if let Some(t) = registry::by_file(name) {
            assert_eq!(t.name, r.kind.unwrap().name, "{name}");
        }
    }
}

#[test]
fn the_pages_say_what_the_code_does() {
    for (name, text) in docs::all(&formats()) {
        let there = std::fs::read_to_string(formats().join(&name)).unwrap_or_default();
        assert_eq!(there, text, "formats/{name} is out of date: cargo run -p umodo-formats --example formats -- docs");
    }
}

#[test]
fn the_readme_names_every_key() {
    let page = std::fs::read_to_string(formats().join("README.md")).unwrap();
    let named = |n: &str| page.contains(&format!("`{n}`"));
    let missing: Vec<&str> = umodo_formats::keys::NAMES
        .iter()
        .map(|n| n.0)
        .filter(|n| !named(n) && !(n[1..].parse::<u32>().is_ok() && n.starts_with('F')) && !n.strip_prefix("Num").is_some_and(|d| d.parse::<u32>().is_ok()))
        .collect();
    assert!(missing.is_empty(), "formats/README.md doesn't name {missing:?}");
}

/// Whatever this version doesn't know is still there after a file was read, changed and written.
#[test]
fn nothing_unknown_is_lost() {
    for (name, text) in examples() {
        let lines = registry::by_text(&text).unwrap().lines;
        let mut docs: Vec<Value> =
            if lines { text.lines().map(|l| serde_json::from_str(l).unwrap()).collect() } else { vec![serde_json::from_str(&text).unwrap()] };
        let mut n = 0;
        fn add(v: &mut Value, n: &mut usize) {
            match v {
                Value::Object(m) => {
                    m.values_mut().for_each(|x| add(x, n));
                    *n += 1;
                    m.insert(format!("later-{n}"), json!({"kept": *n}));
                }
                Value::Array(a) => a.iter_mut().for_each(|x| add(x, n)),
                _ => {}
            }
        }
        docs.iter_mut().for_each(|d| add(d, &mut n));
        assert!(n > 0);
        let with: String = if lines { docs.iter().map(|d| j::line(d) + "\n").collect() } else { j::print(&docs[0]) };
        let back = registry::tidy(&with, None).unwrap();
        assert_eq!(back, with, "{name}");
    }
}

#[test]
fn a_change_touches_only_what_it_changes() {
    let text = std::fs::read_to_string(formats().join("examples/Explorer.ukeys"))
        .unwrap()
        .replace("\"title\": \"Rename\"", "\"title\": \"Rename\",\n      \"glow\": 3");
    let mut f = File::<Keys>::read(&text).unwrap();
    f.data.keys.good_mut().next().unwrap().title = Some("Rename it".into());
    let new = f.text();
    let (a, b): (Vec<&str>, Vec<&str>) = (text.lines().collect(), new.lines().collect());
    let other: Vec<(&&str, &&str)> = a.iter().zip(&b).filter(|(x, y)| x != y).collect();
    assert_eq!((a.len(), other.len()), (b.len(), 1), "{other:#?}");
    assert!(new.contains("\"glow\": 3") && other[0].1.contains("Rename it"));

    let text = std::fs::read_to_string(formats().join("examples/Trip report.stak")).unwrap();
    // A line that somebody wrote in their own way, and one that can't be read.
    let text = text.replace("{\"text\":\"The rest was hotels.\"}", "{ \"text\" : \"The rest was hotels.\" }\n{\"text\":\"half a li");
    let mut f = Lines::<Stak>::read(&text).unwrap();
    assert_eq!(f.notes.len(), 1, "{:?}", f.notes);
    assert!(!f.changed());
    assert_eq!(f.text(), text);
    let i = f.rows.iter().position(|r| r.data.as_ref().is_some_and(|l| l.bullet.is_some())).unwrap();
    f.rows[i].data.as_mut().unwrap().level = Some(2);
    let new = f.text();
    let other = text.lines().zip(new.lines()).filter(|(x, y)| x != y).count();
    assert_eq!((text.lines().count(), other), (new.lines().count(), 1));
}

#[test]
fn faulty_files_open_as_far_as_they_can() {
    // Faults that hands and AIs make.
    let text = "```json\n{\n  // my menu\n  umodo: 'menu/1',\n  \"title\": 5,\n  \"layout\": {\"column\": [{\"button\": \"A\", \"does\": \"a.py\"}, {\"button\": \"B\", \"min\": \"low\"},],},\n}\n```";
    let f = File::<Menu>::read(text).unwrap();
    assert_eq!(f.access, Access::Full);
    assert_eq!(f.data.head.title, None);
    let slots = f.data.layout.as_ref().unwrap().slots();
    assert_eq!(slots.len(), 2);
    let new = f.text();
    // What couldn't be used is still there.
    assert!(new.contains("\"title\": 5") && new.contains("\"min\": \"low\""), "{new}");
    let says: Vec<String> = f.problems().iter().map(|p| p.to_string()).collect();
    assert!(says.iter().any(|s| s.contains("/title: should be a text, but it is a number: 5")), "{says:#?}");

    // One hotkey of a type that this version doesn't know leaves the others alone.
    let text = r#"{"umodo":"keys/1","keys":[{"hotkey":"A","does":"a"},{"hotkey":"B","type":"hum","does":"b"},{"hotkey":"C","does":"c"}]}"#;
    let f = File::<Keys>::read(text).unwrap();
    assert_eq!((f.data.keys.good().count(), f.data.keys.len()), (2, 3));
    assert!(matches!(&f.data.keys.0[1], Thing::Strange(v, _) if v["type"] == "hum"));
    let r = registry::check(text, None);
    assert!(!r.good());
    assert_eq!(r.problems[0].to_string(), "wrong at line 1, /keys/1/type: \"hum\" isn't one of: press, drag, twice, loop, release, quick");

    assert!(matches!(File::<Menu>::read("{\"umodo\":\"keys/1\",\"keys\":[]}"), Err(NotRead::Other(e)) if e == "this is a file of the type keys, not menu"));
    assert!(matches!(File::<Menu>::read("not json"), Err(NotRead::Broken(_))));
    assert!(registry::check("{\"umodo\":\"menue/1\"}", None).problems[0].say.contains("did you mean menu?"));
}

#[derive(Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
struct Plan {
    #[serde(flatten)]
    head: Head,
    #[serde(default)]
    steps: Vec<String>,
}

impl Format for Plan {
    const TYPE: &'static str = "plan";
    const VERSION: u32 = 3;
    const KNOWS: &'static [&'static str] = &["colors"];
    fn head(&self) -> &Head {
        &self.head
    }
    fn migrate(from: u32, v: &mut Value) {
        match from {
            1 => v["steps"] = v["todo"].take(),
            2 => v["steps"] = v["steps"].as_array().into_iter().flatten().map(|s| json!(s.as_str().unwrap_or("").to_uppercase())).collect(),
            _ => {}
        }
        if let Value::Object(m) = v {
            m.shift_remove("todo");
        }
    }
}

#[test]
fn older_and_newer_versions() {
    let d = std::env::temp_dir().join(format!("umodo-files-{}", std::process::id()));
    let p = d.join("a.plan");
    std::fs::create_dir_all(&d).unwrap();
    let old = "{\"umodo\":\"plan/1\",\"todo\":[\"a\",\"b\"],\"other\":1}";
    std::fs::write(&p, old).unwrap();
    let mut f = File::<Plan>::load(&p).unwrap();
    assert_eq!(f.data.steps, ["A", "B"]);
    let s = f.save(&p).unwrap();
    let copy = s.copy.unwrap();
    assert_eq!((std::fs::read_to_string(&copy).unwrap().as_str(), copy.file_name().unwrap().to_str().unwrap()), (old, "a (plan 1).plan"));
    assert_eq!(std::fs::read_to_string(&p).unwrap(), "{\n  \"umodo\": \"plan/3\",\n  \"other\": 1,\n  \"steps\": [\"A\", \"B\"]\n}\n");
    assert!(f.save(&p).unwrap().same);

    // From a newer Umodo: shown, not changed.
    std::fs::write(&p, "{\"umodo\":\"plan/4\",\"steps\":[\"A\"]}").unwrap();
    let mut f = File::<Plan>::load(&p).unwrap();
    assert_eq!(f.data.steps, ["A"]);
    assert!(f.save(&p).unwrap_err().contains("this Umodo only knows plan/3"));
    std::fs::write(&p, "{\"umodo\":\"plan/3\",\"needs\":[\"colors\",\"smells\"]}").unwrap();
    assert!(matches!(File::<Plan>::load(&p).unwrap().access, Access::Look(w) if w.ends_with("doesn't know: smells")));
    std::fs::remove_dir_all(&d).unwrap();
}

#[test]
fn two_writers_of_one_file() {
    let d = std::env::temp_dir().join(format!("umodo-two-{}", std::process::id()));
    std::fs::create_dir_all(&d).unwrap();
    // A menu: an app changes a title while somebody changes the menu's file by hand.
    let p = d.join("a.umenu");
    std::fs::copy(formats().join("examples/Files.umenu"), &p).unwrap();
    let mut f = File::<Menu>::load(&p).unwrap();
    f.data.head.title = Some("All files".into());
    let by_hand = std::fs::read_to_string(&p).unwrap().replace("rename.py", "rename-all.py").replace("\"title\": \"Files\"", "\"title\": \"My files\"");
    std::fs::write(&p, &by_hand).unwrap();
    let s = f.save(&p).unwrap();
    assert!(s.joined && s.conflicts.len() == 1 && s.conflicts[0].dropped == Some(json!("My files")), "{s:?}");
    let now = std::fs::read_to_string(&p).unwrap();
    assert!(now.contains("rename-all.py") && now.contains("All files"));
    assert!(j::line(&f.json()).contains("rename-all.py"), "the app sees the other change too");

    // A stak: a new line here, a changed one there.
    let p = d.join("a.stak");
    std::fs::copy(formats().join("examples/Trip report.stak"), &p).unwrap();
    let mut f = Lines::<Stak>::load(&p).unwrap();
    let mut l = f.rows[0].data.clone().unwrap();
    l.text = Some("Written here.".into());
    f.rows.insert(1, umodo_formats::doc::Row::new(l));
    let by_hand = std::fs::read_to_string(&p).unwrap().replace("The rest was hotels.", "The rest was food.");
    std::fs::write(&p, &by_hand).unwrap();
    assert!(f.save(&p).unwrap().joined);
    let now = std::fs::read_to_string(&p).unwrap();
    assert!(now.contains("Written here.") && now.contains("The rest was food.") && !now.contains("hotels.\"}\n{\"bullet"), "{now}");
    assert_eq!(now.lines().count(), by_hand.lines().count() + 1);
    std::fs::remove_dir_all(&d).unwrap();
}

/// What had to be guessed can be looked up: the file as it was is kept beside the one that was saved. So are comments.
#[test]
fn a_damaged_file_is_kept() {
    let d = std::env::temp_dir().join(format!("umodo-damaged-{}", std::process::id()));
    std::fs::create_dir_all(&d).unwrap();
    let saves = || std::fs::read_dir(d.join("_saves")).map_or(0, |l| l.count());
    let menu = d.join("Files.umenu");
    let good = "{\n  \"umodo\": \"menu/1\",\n  \"layout\": {\"column\": [{\"button\": \"Copy\"}, {\"button\": \"Paste\"}]}\n}\n";
    for (n, (bad, unsure)) in [
        (good.replace("\"Copy\"}", "\"Copy\""), true),
        (good.replace("\"Copy\"}", "\"Copy\", }"), false),
        (good.replace("\"Copy\"}", "\"Copy\"} /* the first one */"), true),
        // The very same again.
        (good.replace("\"Copy\"}", "\"Copy\""), true),
    ]
    .into_iter()
    .enumerate()
    {
        std::fs::write(&menu, &bad).unwrap();
        let before = saves();
        let mut f = File::<Menu>::load(&menu).unwrap();
        assert!(!f.notes.is_empty());
        f.data.head.title = Some(format!("Menu {n}"));
        let done = f.save(&menu).unwrap();
        assert_eq!(done.copy.is_some(), unsure, "{bad}");
        if let Some(c) = done.copy {
            assert_eq!(std::fs::read_to_string(c).unwrap(), bad);
        }
        assert_eq!(saves(), before + usize::from(unsure && n < 3), "{bad}");
        let now = File::<Menu>::load(&menu).unwrap();
        assert!(now.notes.is_empty() && now.data.layout == File::<Menu>::read(good).unwrap().data.layout);
        // Once it is in order, no more copies come.
        f.data.head.title = None;
        assert!(f.save(&menu).unwrap().copy.is_none());
    }
    let stak = d.join("a.stak");
    let bad = "{\"umodo\":\"stak/1\"}\n{\"text\":\"one\"}\n{\"box\":\"Costs,\"id\":\"c7k2\",\"level\":1}\n{\"text\":\"two\"}\n";
    std::fs::write(&stak, bad).unwrap();
    let mut s = Lines::<Stak>::load(&stak).unwrap();
    assert_eq!(s.good().len(), 3);
    assert_eq!(s.text().lines().nth(2), Some("{\"box\":\"Costs\",\"id\":\"c7k2\",\"level\":1}"));
    let copy = s.save(&stak).unwrap().copy.unwrap();
    assert_eq!(std::fs::read_to_string(copy).unwrap(), bad);
    assert!(s.save(&stak).unwrap().same);
    std::fs::remove_dir_all(&d).unwrap();
}

/// Another program writes a file in pieces, with time between them. Nobody takes a piece for the whole.
#[test]
fn half_written() {
    let d = std::env::temp_dir().join(format!("umodo-half-{}", std::process::id()));
    std::fs::create_dir_all(&d).unwrap();
    let (menu, stak) = (d.join("Files.umenu"), d.join("a.stak"));
    let text = |n: usize| {
        let buttons: Vec<Value> = (0..50).map(|i| json!({"button": format!("{n}-{i}")})).collect();
        let lines: String = (0..50).map(|i| format!("{{\"text\":\"{n}-{i}\"}}\n")).collect();
        (j::print(&json!({"umodo": "menu/1", "layout": {"column": buttons}})), format!("{{\"umodo\":\"stak/1\"}}\n{lines}"))
    };
    std::fs::write(&menu, text(0).0).unwrap();
    std::fs::write(&stak, text(0).1).unwrap();
    let over = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let writer = std::thread::spawn({
        let (over, menu, stak) = (over.clone(), menu.clone(), stak.clone());
        move || {
            use std::io::Write;
            let mut rng = fastrand::Rng::with_seed(1);
            for n in 1..15 {
                let (a, b) = text(n);
                for (path, text) in [(&menu, a), (&stak, b)] {
                    let mut f = std::fs::File::create(path).unwrap();
                    // In a line, not between two.
                    let mut at = 0;
                    while at < text.len() {
                        let mut to = (at + rng.usize(200..900)).min(text.len());
                        while to < text.len() && text.as_bytes()[to - 1] == b'\n' {
                            to -= 1;
                        }
                        f.write_all(&text.as_bytes()[at..to]).unwrap();
                        at = to;
                        std::thread::sleep(std::time::Duration::from_millis(rng.u64(1..25)));
                    }
                }
                std::thread::sleep(std::time::Duration::from_millis(rng.u64(20..120)));
            }
            over.store(true, std::sync::atomic::Ordering::Relaxed);
        }
    });
    let mut read = 0;
    while !over.load(std::sync::atomic::Ordering::Relaxed) {
        let m = File::<Menu>::load(&menu).unwrap();
        let whole = m.json()["layout"]["column"].as_array().unwrap().len();
        assert_eq!((whole, m.notes.len()), (50, 0));
        let s = Lines::<Stak>::load(&stak).unwrap();
        assert_eq!((s.good().len(), s.notes.len()), (50, 0));
        read += 1;
    }
    writer.join().unwrap();
    assert!(read > 5, "{read}");
    std::fs::remove_dir_all(&d).unwrap();
}

/// Files that were damaged at random never make anything crash, and what is written afterwards can always be read.
#[test]
fn damaged_files() {
    let all = examples();
    let more: usize = std::env::var("MORE").ok().and_then(|m| m.parse().ok()).unwrap_or(1);
    let threads: Vec<_> = (0..8u64)
        .map(|seed| {
            let all = all.clone();
            std::thread::spawn(move || {
                let mut rng = fastrand::Rng::with_seed(seed);
                let mut read = 0;
                for n in 0..60 * more {
                    let (name, text) = &all[(n + seed as usize * 7) % all.len()];
                    let mut b: Vec<char> = text.chars().collect();
                    for _ in 0..rng.usize(1..6) {
                        let i = rng.usize(..b.len());
                        match rng.u8(..6) {
                            0 => b.truncate(i.max(20)),
                            1 => drop(b.remove(i)),
                            2 => b[i] = *rng.choice(&['"', '{', '}', '[', ']', ',', ':', '\\', '\n', '0', 'x', '\u{1F600}']).unwrap(),
                            3 => b.insert(i, *rng.choice(&['"', '{', '}', '[', ']', ',', ':', '-', '1']).unwrap()),
                            4 => {
                                let k = (i + rng.usize(1..40)).min(b.len());
                                b.drain(i..k);
                            }
                            _ => {
                                let k = (i + rng.usize(1..40)).min(b.len());
                                let part: Vec<char> = b[i..k].to_vec();
                                let at = rng.usize(..=b.len());
                                b.splice(at..at, part);
                            }
                        }
                        if b.is_empty() {
                            break;
                        }
                    }
                    let bad: String = b.into_iter().collect();
                    let _ = registry::check(&bad, Some(name));
                    if let Ok(t) = registry::tidy(&bad, Some(name)) {
                        read += 1;
                        let again = registry::tidy(&t, Some(name)).unwrap_or_else(|e| panic!("{name}: {e}\n--- damaged\n{bad}\n--- written\n{t}"));
                        assert_eq!(again, t, "{name}: writing twice isn't the same\n--- damaged\n{bad}");
                    }
                }
                read
            })
        })
        .collect();
    let read: usize = threads.into_iter().map(|t| t.join().unwrap()).sum();
    assert!(read > 100 * more, "only {read} of the damaged files could be read");
}

/// All places in a value with what stands there: `a/0/b = 5`.
fn places(v: &Value, at: String, out: &mut std::collections::HashSet<String>) {
    match v {
        Value::Object(m) if !m.is_empty() => m.iter().for_each(|(k, v)| places(v, format!("{at}/{k}"), out)),
        Value::Array(l) if !l.is_empty() => l.iter().enumerate().for_each(|(i, v)| places(v, format!("{at}/{i}"), out)),
        v => drop(out.insert(format!("{at} = {v}"))),
    }
}

/// Every example, each time with another letter missing, or there twice: how many still open, and how much of them is as it
/// was. `ALL=1 cargo test -p umodo-formats --test files one_letter -- --nocapture` does so for every letter and tells the
/// numbers; with `TELL=1` also the worst.
#[test]
fn one_letter_missing_or_too_many() {
    let tell = std::env::var_os("TELL").is_some();
    let step = if std::env::var_os("ALL").is_some() { 8 } else { 104 };
    let all: Vec<(String, String)> = examples().into_iter().filter(|(_, x)| registry::by_text(x).is_some_and(|t| !t.lines)).collect();
    for twice in [false, true] {
        let parts: Vec<_> = (0..8)
            .map(|part| {
                let all = all.clone();
                std::thread::spawn(move || {
                    let (mut tries, mut usual, mut opens, mut kept) = (0, 0, 0, 0.);
                    for (name, text) in &all {
                        let mut whole = Default::default();
                        places(&serde_json::from_str(text).unwrap(), String::new(), &mut whole);
                        for (i, c) in text.char_indices().filter(|x| !x.1.is_whitespace()).skip(part).step_by(step) {
                            let to = i + c.len_utf8();
                            let bad = if twice { format!("{}{c}{}", &text[..to], &text[to..]) } else { format!("{}{}", &text[..i], &text[to..]) };
                            let fine = serde_json::from_str::<Value>(&bad).is_ok();
                            tries += 1;
                            usual += usize::from(fine);
                            let place = || {
                                format!(
                                    "{name}: {:?} [{c}] {:?}",
                                    &text[text[..i].rfind('\n').map_or(0, |n| n + 1)..i],
                                    text[to..].lines().next().unwrap_or("")
                                )
                            };
                            let (_, repairs) = umodo_formats::json::read(&bad).unwrap_or_default();
                            assert!(!repairs.is_empty() || fine, "{name}: read without a word\n{bad}");
                            match registry::tidy(&bad, Some(name)) {
                                Ok(tidy) => {
                                    let mut left = Default::default();
                                    places(&serde_json::from_str(&tidy).unwrap(), String::new(), &mut left);
                                    let share = whole.intersection(&left).count() as f64 / whole.len() as f64;
                                    if tell && share < 0.8 {
                                        println!("{:.0} % {}\n     {:?}", share * 100., place(), repairs.iter().map(|r| &r.what).collect::<Vec<_>>());
                                    }
                                    opens += 1;
                                    kept += share;
                                }
                                Err(e) if tell => println!("not read: {}\n     {e}", place()),
                                Err(_) => {}
                            }
                        }
                    }
                    (tries, usual, opens, kept)
                })
            })
            .collect();
        let n = parts.into_iter().map(|t| t.join().unwrap()).fold((0, 0, 0, 0.), |a, b| (a.0 + b.0, a.1 + b.1, a.2 + b.2, a.3 + b.3));
        let share = |x: f64| 100. * x / n.0 as f64;
        let what = if twice { "twice" } else { "missing" };
        println!(
            "one letter {what}: {} tries. Open: {:.1} %, in a usual reader {:.1} %. As it was: {:.1} %",
            n.0,
            share(n.2 as f64),
            share(n.1 as f64),
            share(n.3)
        );
        assert!(share(n.2 as f64) > 99. && share(n.3) > 95.);
    }
}

/// The checker of this crate says the same as the usual one, for good files and for broken ones.
#[test]
fn the_schemas_are_ordinary_json_schemas() {
    for t in TYPES {
        for (s, first) in [(Some(t.schema), true), (t.line_schema, false)] {
            let Some(s) = s else { continue };
            let usual = jsonschema::draft202012::new(s).unwrap_or_else(|e| panic!("{}: {e}", t.name));
            let mut rng = fastrand::Rng::with_seed(7);
            for (name, text) in examples().iter().filter(|(_, x)| registry::by_text(x).is_some_and(|y| y.name == t.name)) {
                let docs: Vec<Value> = if t.lines {
                    text.lines().enumerate().filter(|(i, _)| (*i == 0) == first).map(|(_, l)| serde_json::from_str(l).unwrap()).collect()
                } else {
                    vec![serde_json::from_str(text).unwrap()]
                };
                for d in docs {
                    assert!(usual.is_valid(&d), "{name}: {:?}", usual.iter_errors(&d).map(|e| format!("{} {e}", e.instance_path())).collect::<Vec<_>>());
                    for _ in 0..30 {
                        let mut v = d.clone();
                        spoil(&mut v, &mut rng);
                        let ours = schema::check(s, &v).iter().any(|p| p.grade == schema::Grade::Wrong);
                        assert_eq!(
                            !ours,
                            usual.is_valid(&v),
                            "{name}: {}\nours: {:?}\nusual: {:?}",
                            j::line(&v),
                            schema::check(s, &v),
                            usual.iter_errors(&v).map(|e| format!("{} {e}", e.instance_path())).collect::<Vec<_>>()
                        );
                    }
                }
            }
        }
    }
}

/// Puts something else into one place of a file.
fn spoil(v: &mut Value, rng: &mut fastrand::Rng) {
    let deeper = rng.u8(..4) > 0;
    match v {
        Value::Object(m) if deeper && !m.is_empty() => {
            let i = rng.usize(..m.len());
            spoil(m.values_mut().nth(i).unwrap(), rng)
        }
        Value::Array(a) if deeper && !a.is_empty() => {
            let i = rng.usize(..a.len());
            spoil(&mut a[i], rng)
        }
        Value::Object(m) if rng.bool() && !m.is_empty() => {
            let k = m.keys().nth(rng.usize(..m.len())).unwrap().clone();
            m.shift_remove(&k);
        }
        v => {
            *v = rng
                .choice(&[json!(5), json!("word"), json!([]), json!({}), json!(true), json!(-1.5), json!(["a", 1]), json!({"button": 1}), json!(400)])
                .unwrap()
                .clone()
        }
    }
}

/// The type is its first key, also if nobody gave it one.
#[test]
fn a_new_file_says_what_it_is() {
    let space = umodo_formats::types::own::Space { id: "x".into(), ..Default::default() };
    assert_eq!(File::new(space).json(), json!({"umodo": "space/1", "id": "x"}));
    let lines = Lines::new(umodo_formats::types::track::TrackHead::default(), vec![]);
    assert_eq!(lines.text(), "{\"umodo\":\"track/1\"}\n");
}
