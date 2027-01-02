//! Files that are items: what is said about them stays with them, whatever happens to the files.

mod common;
use common::{Dir, act, found, rename, rows, say, until, until_is};
use serde_json::{Value, json};
use std::fs;
use std::time::Duration;
use umodex::Umodex;
use umodo_formats::types::info::Act;

#[test]
fn said_and_found() {
    let d = Dir::new("said");
    let (a, b, c) = (d.write("Music/Sinnerman.flac", "la"), d.write("Music/Feeling Good.flac", "lala"), d.write("Pictures/a.png", "x"));
    let u = d.open("pc");
    say(&u, &a, json!({"is": "song", "set": {"rating": 5, "year": 1965}, "add": {"tag": ["live", "jazz/vocal"]}}));
    say(&u, &b, json!({"is": "song", "set": {"rating": 3, "year": 1965}}));
    say(&u, &c, json!({"add": {"tag": "live"}}));
    for (text, want) in [
        ("rating:>4", vec!["Sinnerman.flac"]),
        ("@song", vec!["Feeling Good.flac", "Sinnerman.flac"]),
        ("@songs rating:<4", vec!["Feeling Good.flac"]),
        ("#live", vec!["a.png", "Sinnerman.flac"]),
        ("#jazz", vec!["Sinnerman.flac"]),
        ("#live !#jazz", vec!["a.png"]),
        ("#live ext:flac", vec!["Sinnerman.flac"]),
        ("@audio rating:3..4", vec!["Feeling Good.flac"]),
        ("year:1965 sinner", vec!["Sinnerman.flac"]),
        ("ext:flac;png rating:\"\"", vec!["a.png"]),
        ("!rating:* @file", vec!["a.png"]),
        ("year:1965 | #live", vec!["a.png", "Feeling Good.flac", "Sinnerman.flac"]),
        ("by:user @file", vec!["a.png", "Feeling Good.flac", "Sinnerman.flac"]),
    ] {
        assert_eq!(found(&u, text), want, "{text}");
    }
    let names = |sort: &str| rows(&u, "ext:flac;png", sort).into_iter().map(|r| r.title).collect::<Vec<_>>();
    assert_eq!(names("rating"), ["Feeling Good.flac", "Sinnerman.flac", "a.png"]);
    assert_eq!(names("rating desc"), ["Sinnerman.flac", "Feeling Good.flac", "a.png"]);
    let r = &rows(&u, "sinnerman", "name")[0];
    assert_eq!((r.kind.as_str(), json!(r.infos)), ("song", json!({"rating": 5, "year": 1965, "tag": ["live", "jazz/vocal"]})));
    // What something is as an item can say more than what its file is, and not all songs are known to be songs.
    d.write("Music/noise.flac", "sch");
    until("the other sound", || found(&u, "ext:flac").len() == 3);
    let kinds = |by: &str| {
        let p = u.search(umodex::ask::Ask::from("ext:flac;png").sort("name").unwrap().group(by).unwrap(), 0..9);
        p.groups.iter().map(|g| format!("{} {}", g.value.as_str().unwrap_or_default(), g.count)).collect::<Vec<_>>()
    };
    assert_eq!((kinds("kind"), kinds("file-kind")), (vec!["audio 1".to_string(), "image 1".into(), "song 2".into()], vec!["audio 3".to_string(), "image 1".into()]));
    // The same after a new start, from the logs alone.
    drop(u);
    let u = d.open("pc");
    assert_eq!(found(&u, "@song rating:>4 #live"), ["Sinnerman.flac"]);
}

#[test]
fn files_that_move() {
    let d = Dir::new("move");
    let a = d.write("one/a.txt", "a file");
    d.write("one/sub/b.txt", "another");
    let u = d.open("pc");
    say(&u, &a, json!({"set": {"rating": 4}}));
    say(&u, &d.path("one/sub/b.txt"), json!({"set": {"rating": 2}}));
    say(&u, &d.path("one"), json!({"set": {"rating": 1}}));
    let id = u.id_of(&a).unwrap();
    let at =
        |u: &Umodex, text: &str| rows(u, text, "name").into_iter().filter_map(|r| r.file).map(|f| f.path.trim_end_matches('/').to_string()).collect::<Vec<_>>();
    // Renamed.
    rename(&a, d.path("one/new name.txt")).unwrap();
    until("renamed", || at(&u, "rating:4") == [d.path("one/new name.txt")]);
    // Into another folder.
    fs::create_dir(d.path("two")).unwrap();
    rename(d.path("one/new name.txt"), d.path("two/c.txt")).unwrap();
    until("moved", || at(&u, "rating:4") == [d.path("two/c.txt")]);
    // The folder of another one.
    rename(d.path("one"), d.path("two/one")).unwrap();
    until("with its folder", || at(&u, "rating:2") == [d.path("two/one/sub/b.txt")] && at(&u, "rating:1") == [d.path("two/one")]);
    // Written anew by a program that puts another file in its place.
    d.write("two/tmp", "longer than it was");
    rename(d.path("two/tmp"), d.path("two/c.txt")).unwrap();
    until("replaced", || rows(&u, "rating:4", "name").iter().any(|r| r.file.as_ref().is_some_and(|f| f.size == 18)));
    assert_eq!(u.id_of(&d.path("two/c.txt")), Some(id));
    // Everything that happened is written down.
    until("the log", || u.state().path_of(0) == Some(d.path("two/c.txt")) && u.state().path_of(1) == Some(d.path("two/one/sub/b.txt")));
    drop(u);
    let u = d.open("pc");
    assert_eq!(at(&u, "rating:2;4"), [d.path("two/one/sub/b.txt"), d.path("two/c.txt")]);
    // Deleted, and there again.
    fs::remove_file(d.path("two/c.txt")).unwrap();
    until("gone", || rows(&u, "rating:4", "name").iter().any(|r| r.missing));
    assert!(found(&u, "c.txt").is_empty(), "not in a search for files");
    d.write("two/c.txt", "restored");
    until("back", || at(&u, "rating:4") == [d.path("two/c.txt")]);
}

/// The same file by another path: through a link, and with other capitals where they don't count.
#[test]
fn other_paths() {
    let d = Dir::new("paths");
    let a = d.write("Some folder/a.txt", "a");
    let u = d.open("pc");
    let id = u.about(&a).unwrap();
    say(&u, &a, json!({"set": {"rating": 4}}));
    let real = u.id_of(&a);
    assert!(real.is_some() && id.item.is_some());
    if let Some(l) = d.link() {
        assert_eq!(u.id_of(&format!("{l}/Some folder/a.txt")), real, "{l}");
        say(&u, &format!("{l}/Some folder/a.txt"), json!({"set": {"year": 1965}}));
        assert_eq!(found(&u, "rating:4 year:1965"), ["a.txt"]);
        // Something new, that the index can't know yet.
        fs::write(d.path("Some folder/new.txt"), "n").unwrap();
        say(&u, &format!("{l}/Some folder/new.txt"), json!({"set": {"rating": 5}}));
        until("the new one", || rows(&u, "rating:5", "name").iter().any(|r| r.file.as_ref().is_some_and(|f| f.path == d.path("Some folder/new.txt"))));
    }
    let other = d.path("SOME folder/A.txt");
    match fs::metadata(&other) {
        Ok(_) => assert_eq!(u.id_of(&other), real),
        // Another file, that isn't there.
        Err(_) => assert_eq!(u.id_of(&other), None),
    }
}

/// Files that were moved while nobody was there to see it.
#[test]
fn found_again() {
    let d = Dir::new("again");
    let text = "x".repeat(300_000);
    let (a, b, c) = (d.write("a.bin", &text), d.write("b.txt", "bee"), d.write("folder/c.txt", "sea"));
    let u = d.open("pc");
    for (p, r) in [(&a, 1), (&b, 2), (&c, 3)] {
        say(&u, p, json!({"set": {"rating": r}}));
    }
    drop(u);
    fs::create_dir(d.path("else")).unwrap();
    // Another name, so only its number or its content can tell; and another file with its name and size.
    rename(&a, d.path("else/z.bin")).unwrap();
    d.write("else/2/b.txt", "wax");
    fs::copy(&b, d.path("else/b.txt")).unwrap();
    fs::remove_file(&b).unwrap();
    rename(d.path("folder"), d.path("else/folder")).unwrap();
    let u = d.open("pc");
    let at = |text: &str| rows(&u, text, "name").into_iter().map(|r| r.file.map(|f| f.path)).collect::<Vec<_>>();
    let numbered = seekore::sys::number_of(&d.path("else/z.bin")).is_some();
    if numbered {
        until("by its number", || at("rating:1") == [Some(d.path("else/z.bin"))]);
    }
    until("by name and content", || at("rating:2") == [Some(d.path("else/b.txt"))]);
    until("in its folder", || at("rating:3") == [Some(d.path("else/folder/c.txt"))]);
}

/// A file that goes into a new folder doesn't take the others with it, and what is moved twice in a row is where it is at
/// last.
#[test]
fn into_a_new_folder() {
    let d = Dir::new("new");
    let names = ["a", "b", "c", "d"];
    let files: Vec<String> = names.iter().map(|n| d.write(&format!("old/{n}.txt"), &format!("this is {n}"))).collect();
    if seekore::sys::number_of(&files[0]).is_none() {
        return;
    }
    let u = d.open("pc");
    files.iter().enumerate().for_each(|(i, f)| say(&u, f, json!({"set": {"rating": i}})));
    // Where the items are, as far as they know.
    let at = |u: &Umodex| (0..4).map(|i| u.state().path_of(i).unwrap().strip_prefix(&d.path("")).unwrap()[1..].to_string()).collect::<Vec<_>>();
    let there = |u: &Umodex| (0..4).all(|i| !u.state().is_missing(i));
    drop(u);
    fs::create_dir(d.path("one")).unwrap();
    rename(&files[0], d.path("one/a.txt")).unwrap();
    let u = d.open("pc");
    until_is("moved while it was off", ["one/a.txt", "old/b.txt", "old/c.txt", "old/d.txt"].map(String::from).to_vec(), || at(&u));
    fs::create_dir(d.path("two")).unwrap();
    rename(&files[1], d.path("two/b.txt")).unwrap();
    rename(d.path("two"), d.path("three")).unwrap();
    rename(d.path("old"), d.path("other")).unwrap();
    rename(d.path("other/c.txt"), d.path("three/x.txt")).unwrap();
    rename(d.path("other"), d.path("three/last")).unwrap();
    let want = ["one/a.txt", "three/b.txt", "three/x.txt", "three/last/d.txt"].map(String::from).to_vec();
    until_is("moved", want.clone(), || at(&u));
    until("all there", || there(&u));
    assert_eq!(found(&u, "rating:0..3"), ["a.txt", "b.txt", "d.txt", "x.txt"]);
    drop(u);
    let u = d.open("pc");
    assert_eq!(at(&u), want, "by the logs alone");
    until("all there again", || there(&u));
}

/// The same files on two devices, whose logs are kept in step.
#[test]
fn two_devices() {
    let d = Dir::new("devices");
    let a = d.write("a.txt", "the same everywhere");
    let u = d.open("pc");
    // The phone has the file at another place.
    let logs = d.0.join("logs/phone");
    fs::create_dir_all(&logs).unwrap();
    let t = umodex::anchor::target(&a, true).unwrap();
    let line = json!({"time": "2026-11-01T10:00:00.000001Z", "item": "019a0000-0000-7000-8000-000000000001", "set": {"rating": 5}, "of": {"file": "/storage/emulated/0/Music/a.txt", "size": t.size, "quick": t.quick}});
    fs::write(logs.join("2026-11.jsonl"), format!("{}\n{line}\n", json!({"umodo": "store/1", "device": "phone"}))).unwrap();
    until("found by its content", || rows(&u, "rating:5", "name").iter().any(|r| r.file.as_ref().is_some_and(|f| f.path == a)));
    say(&u, &a, json!({"add": {"tag": "both"}}));
    assert_eq!(found(&u, "#both rating:5"), ["a.txt"]);
    // More lines come later, one of them only half.
    let more = |s: &str| {
        use std::io::Write;
        fs::OpenOptions::new().append(true).open(logs.join("2026-11.jsonl")).unwrap().write_all(s.as_bytes()).unwrap();
    };
    more("{\"time\":\"2026-11-01T10:00:01.000001Z\",\"item\":\"019a0000-0000-7000-8000-000000000001\",\"set\":{\"ra");
    std::thread::sleep(std::time::Duration::from_millis(50));
    u.catch_up();
    more("ting\":1}}\n");
    until("the rest of the line", || found(&u, "rating:1") == ["a.txt"]);
}

/// Something was said about the same file on two devices before either knew of the other.
#[test]
fn said_on_two_devices() {
    let d = Dir::new("said-twice");
    let big = |c: &str| c.repeat(5000);
    let (a, b) = (d.write("Music/a.flac", &big("a")), d.write("Music/b.flac", &big("b")));
    d.write("Copies/b.flac", &big("b"));
    let (small, one, two) = (d.write("Notes/empty.txt", ""), d.write("one.bin", &big("1")), d.write("two.bin", &big("2")));
    let u = d.open("pc");
    for (p, r) in [(&a, 1), (&b, 2), (&small, 3), (&one, 4)] {
        say(&u, p, json!({"set": {"rating": r}, "add": {"tag": "pc"}}));
    }
    let (ours, theirs) = (u.id_of(&a).unwrap(), |n: u8| format!("019a0000-0000-7000-8000-00000000000{n}"));
    let logs = d.0.join("logs/phone");
    fs::create_dir_all(&logs).unwrap();
    let line = |n: u8, path: &str, like: &str| {
        let t = umodex::anchor::target(like, true).unwrap();
        json!({"time": format!("2026-11-01T10:00:00.00000{n}Z"), "item": theirs(n), "add": {"tag": "phone", "year": 1960 + n as i32}, "of": {"file": format!("/storage/emulated/0/{path}"), "size": t.size, "quick": t.quick}}).to_string()
    };
    let lines = [
        json!({"umodo": "store/1", "device": "phone"}).to_string(),
        line(1, "Music/a.flac", &a),
        line(2, "Music/b.flac", &b),
        // Many files are empty and have a common name.
        line(3, "Download/empty.txt", &small),
        // The phone has it twice, and nobody can know which one it is.
        line(4, "one.bin", &one),
        line(5, "Copies/one.bin", &one),
        // Nobody has said anything about this one here.
        line(6, "two.bin", &two),
    ];
    fs::write(logs.join("2026-11.jsonl"), lines.join("\n") + "\n").unwrap();
    until_is("the same", vec!["a.flac".to_string(), "b.flac".into()], || found(&u, "#pc #phone"));
    assert_eq!(u.id_of(&a).unwrap(), ours.min(umodex::id(&theirs(1)).unwrap()));
    assert_eq!(found(&u, "rating:1 year:1961"), ["a.flac"]);
    until_is("only on the phone", vec!["two.bin".to_string()], || found(&u, "#phone !#pc @file").into_iter().filter(|n| n == "two.bin").collect());
    assert_eq!(rows(&u, "#phone !#pc", "name").iter().filter(|r| r.file.is_none()).count(), 3, "the empty one, and the two copies");
    // Said once, and not again and again.
    u.catch_up();
    u.catch_up();
    let log: String = fs::read_dir(d.0.join("logs/pc")).unwrap().flatten().map(|f| fs::read_to_string(f.path()).unwrap()).collect();
    assert_eq!(log.matches("same-as").count(), 2, "{log}");
}

/// Files that are only on another device are found by their paths as those of this one are.
#[test]
fn paths_elsewhere() {
    let d = Dir::new("elsewhere");
    d.write("a.txt", "something");
    let logs = d.0.join("logs/phone");
    fs::create_dir_all(&logs).unwrap();
    let paths = ["Work/Rockets/plan.txt", "Work/Rockets old/list.txt", "Notes/Work/picture.png", "Notes/Work/more/last.png", "Notes/homework/none.png"];
    let line = |(i, p): (usize, &&str)| {
        json!({"time": format!("2026-11-01T10:00:0{i}Z"), "item": format!("019a0000-0000-7000-8000-00000000000{i}"), "add": {"tag": "phone"}, "of": {"file": format!("/storage/emulated/0/{p}")}}).to_string()
    };
    let lines: Vec<String> = std::iter::once(json!({"umodo": "store/1", "device": "phone"}).to_string()).chain(paths.iter().enumerate().map(line)).collect();
    fs::write(logs.join("2026-11.jsonl"), lines.join("\n") + "\n").unwrap();
    // The same ones are here too, and nobody has said anything about them.
    paths.iter().for_each(|p| _ = d.write(&format!("here/{p}"), "a"));
    let u = d.open("pc");
    let see = |text: &str| {
        let l = rows(&u, text, "name").into_iter().filter(|r| r.title != "a.txt").map(|r| r.title.split('.').next().unwrap().to_string());
        l.collect::<Vec<_>>().join(",")
    };
    let there = |text: &str| see(&format!("#phone {text}"));
    until_is("those of the phone", "last,list,none,picture,plan".into(), || there(""));
    for (text, want) in [
        ("in:work", "last,list,picture,plan"),
        ("in:work/rockets", "plan"),
        ("in:/storage/emulated/0/Work", "list,plan"),
        ("in:/Work", ""),
        ("in:*work", "last,list,none,picture,plan"),
        ("work/rockets", "list,plan"),
        ("/work/", "last,list,picture,plan"),
        ("work/", "last,list,none,picture,plan"),
        ("work/*.png", "picture"),
        ("/work/*.png", "picture"),
        ("/work/**/*.png", "last,picture"),
        ("!in:work", "none"),
        ("path:rockets", "list,plan"),
        ("path:ends:.png", "last,none,picture"),
    ] {
        assert_eq!(there(text), want, "{text}");
        if !text.contains("/storage") {
            assert_eq!(see(&format!("file: !#phone {text}")), want, "{text} here");
        }
    }
}

/// A file with infos takes the place of another one with infos.
#[test]
fn one_over_another() {
    let d = Dir::new("over");
    let (a, b) = (d.write("a.txt", "first"), d.write("b.txt", "second one"));
    let u = d.open("pc");
    say(&u, &a, json!({"set": {"rating": 1}}));
    say(&u, &b, json!({"set": {"rating": 2}}));
    let (x, y) = (u.id_of(&a), u.id_of(&b));
    rename(&b, &a).unwrap();
    let seen = |u: &Umodex| rows(u, "rating:1..2", "rating").into_iter().map(|r| (r.missing, r.file.map(|f| f.path))).collect::<Vec<_>>();
    let numbered = seekore::sys::number_of(&a).is_some();
    if numbered {
        let want = vec![(true, None), (false, Some(a.clone()))];
        until_is("the second one is there now", want.clone(), || seen(&u));
        assert_eq!(u.id_of(&a), y);
        until("written down", || u.state().path_of(1) == Some(a.clone()));
        drop(u);
        let u = d.open("pc");
        assert_eq!(seen(&u), want, "after a new start");
        // Something else in its place: that is still the second one, as programs save.
        d.write("tmp", "third");
        rename(d.path("tmp"), &a).unwrap();
        until("another file", || rows(&u, "rating:2", "name").iter().any(|r| r.file.as_ref().is_some_and(|f| f.size == 5)));
        assert_eq!(seen(&u), want);
        rename(&a, &b).unwrap();
        until_is("back", vec![(true, None), (false, Some(b.clone()))], || seen(&u));
        d.write("a.txt", "first");
        until_is("both", vec![(false, Some(a.clone())), (false, Some(b.clone()))], || seen(&u));
        assert_eq!((u.id_of(&a), u.id_of(&b)), (x, y));
    } else {
        // Where files have no numbers, nobody can know that it isn't a new one.
        until("the first one", || seen(&u).contains(&(false, Some(a.clone()))));
    }
}

/// Files that change places, all with the same size and time, and each with its own number in it as its rating.
struct Places(Dir);

type Seen = (u64, Option<String>, Option<String>);

impl Places {
    /// (No two folders have files with the same content: a missing one would be looked for in the other.)
    fn put(&self, p: &str, text: &str) -> String {
        let p = self.0.write(p, &format!("{text} {}", p.split('/').next().unwrap()));
        let time = std::time::SystemTime::now() - Duration::from_secs(5000);
        fs::File::options().write(true).open(&p).unwrap().set_modified(time).unwrap();
        p
    }

    /// Makes them in this folder, and says something about each. Returns whether files have numbers here.
    fn make(&self, u: &Umodex, to: &str) -> bool {
        for (f, n) in ["two/a", "two/b", "three/a", "three/b", "three/c", "on/a", "on/b", "over/a", "over/b", "saved/a", "saved/b"].into_iter().zip(1..) {
            say(u, &self.put(&format!("{to}/{f}"), &format!("{n:>2}")), json!({"set": {"rating": n}}));
        }
        until_is(to, (1..12).collect::<Vec<_>>(), || self.seen(u, to).into_iter().filter(|x| x.1.is_some()).map(|x| x.0).collect());
        seekore::sys::number_of(&self.0.path(&format!("{to}/two/a"))).is_some()
    }

    fn mv(&self, to: &str, l: &[(&str, &str)]) {
        l.iter().for_each(|(a, b)| rename(self.0.path(&format!("{to}/{a}")), self.0.path(&format!("{to}/{b}"))).unwrap());
    }

    fn change(&self, to: &str) {
        self.mv(to, &[("two/a", "two/x"), ("two/b", "two/a"), ("two/x", "two/b")]);
        self.mv(to, &[("three/a", "three/x"), ("three/c", "three/a"), ("three/b", "three/c"), ("three/x", "three/b")]);
        self.mv(to, &[("on/b", "on/c"), ("on/a", "on/b"), ("over/a", "over/b")]);
    }

    /// Each rating, where its file is, if it is there, and what is in that one.
    fn seen(&self, u: &Umodex, to: &str) -> Vec<Seen> {
        let of = |r: umodex::results::Row| {
            let path = r.file.map(|f| f.path);
            // The index may still have the place where it was a moment ago.
            let text = path.as_ref().and_then(|p| Some(fs::read_to_string(p).ok()?[..2].to_string()));
            (r.infos["rating"].as_u64().unwrap(), path.map(|p| p[self.0.path(to).len() + 1..].to_string()), text)
        };
        let near = |r: &umodex::results::Row| r.file.as_ref().map(|f| f.path.clone()).or(r.path.clone()).is_some_and(|p| p.starts_with(&self.0.path(to)));
        rows(u, "rating:*", "rating").into_iter().filter(near).map(of).collect()
    }

    fn want() -> Vec<Seen> {
        let is = |(p, n): (&str, u64)| (n, Some(p.to_string()).filter(|p| !p.is_empty()), Some(format!("{n:>2}")).filter(|_| !p.is_empty()));
        ["two/b", "two/a", "three/b", "three/c", "three/a", "on/b", "on/c", "over/b", "", "saved/a", "saved/b"].into_iter().zip(1..).map(is).collect()
    }
}

#[test]
fn changed_places() {
    let p = Places(Dir::new("places"));
    let d = &p.0;
    let u = d.open("pc");
    if !p.make(&u, "while it is there") {
        return;
    }
    p.change("while it is there");
    until_is("while it is there", Places::want(), || p.seen(&u, "while it is there"));
    drop(u);
    for to in ["what was known is kept", "all is new"] {
        let u = d.open("pc");
        p.make(&u, to);
        drop(u);
        p.change(to);
        // This one was only saved, and what it was before is in the place of another one.
        p.mv(to, &[("saved/a", "saved/a~")]);
        p.put(&format!("{to}/saved/a"), "10");
        p.mv(to, &[("saved/a~", "saved/b")]);
        if to == "all is new" {
            fs::remove_dir_all(d.0.join("index-pc")).unwrap();
        }
        let u = d.open("pc");
        let mut want = Places::want();
        want[10].2 = Some("10".into());
        until_is(to, want, || p.seen(&u, to));
    }
}

/// Two change places, and right after that somebody speaks of them: of those that are there now.
#[test]
fn changed_places_and_said() {
    let d = Dir::new("and-said");
    let u = d.open("pc");
    let (a, b, c) = (d.write("one/a.txt", "1"), d.write("two/b.txt", "22"), d.path("between"));
    if seekore::sys::number_of(&a).is_none() {
        return;
    }
    say(&u, &a, json!({"set": {"rating": 1}}));
    say(&u, &b, json!({"set": {"rating": 2}}));
    let is = |p: &str| u.about(p).unwrap().item.unwrap();
    let mut ids = [is(&a), is(&b)];
    let mut rng = fastrand::Rng::with_seed(1);
    for i in 0..300 {
        for (from, to) in [(&a, &c), (&b, &a), (&c, &b)] {
            std::thread::sleep(Duration::from_micros([0, rng.u64(0..300), rng.u64(0..9000)][rng.usize(0..3)]));
            rename(from, to).unwrap();
        }
        ids.swap(0, 1);
        let now = [is(&b), is(&a)];
        assert!(now[0] == ids[1] && now[1] == ids[0], "{i}: {now:?} and not {ids:?} the other way around");
    }
}

/// Something is said about a file as soon as it has another name or is in another folder: also where files have no numbers, as in
/// the shared storage of Android, it is what it was.
#[test]
fn moved_and_said() {
    let d = Dir::new("moved-said");
    let u = d.open("pc");
    let mut rng = fastrand::Rng::with_seed(2);
    let mut at: Vec<String> = (0..30).map(|i| d.write(&format!("one/{i}.txt"), &"x".repeat(i + 1))).collect();
    at.iter().for_each(|p| say(&u, p, json!({"set": {"rating": 1}})));
    let ids: Vec<String> = at.iter().map(|p| u.about(p).unwrap().item.unwrap()).collect();
    until("the index has all of them", || at.iter().all(|p| u.row_of(p).is_some()));
    for round in 0..4 {
        for (i, p) in at.iter_mut().enumerate() {
            let to = d.path(&format!("{}/{i} {round}.txt", ["one", "two", "two/three"][rng.usize(..3)]));
            fs::create_dir_all(std::path::Path::new(&to).parent().unwrap()).unwrap();
            rename(&*p, &to).unwrap();
            std::thread::sleep(Duration::from_micros([0, rng.u64(0..300), rng.u64(0..9000)][rng.usize(0..3)]));
            assert_eq!(u.about(&to).unwrap().item.as_ref(), Some(&ids[i]), "{round}: {p} is {to} now");
            *p = to;
        }
    }
}

/// A copy has the same in it as the file that was moved, but nobody has said anything about it.
#[test]
fn copied_and_moved() {
    let d = Dir::new("copied-moved");
    let u = d.open("pc");
    for i in 0..20 {
        let (a, b, c) = (d.write(&format!("{i}.txt"), &"x".repeat(i + 1)), d.path(&format!("{i} copy.txt")), d.path(&format!("{i} moved.txt")));
        say(&u, &a, json!({"set": {"rating": 1}}));
        let id = u.about(&a).unwrap().item;
        std::thread::sleep(Duration::from_millis(5));
        fs::copy(&a, &b).unwrap();
        // Windows gives a copy the time of the original.
        fs::File::options().write(true).open(&b).unwrap().set_modified(std::time::SystemTime::now()).unwrap();
        rename(&a, &c).unwrap();
        if i % 2 == 0 {
            until("the index has the copy", || u.row_of(&b).is_some());
        }
        assert_ne!(u.about(&b).unwrap().item, id, "{b} is a copy");
        assert_eq!(u.about(&c).unwrap().item, id, "{c} is the one that was moved");
    }
}

/// Two change places, their folder gets another name, and one of them is saved right after that, as Word does it: what is said
/// about it is about the file that is there now, not about the one that was there first.
#[test]
fn moved_and_saved() {
    let d = Dir::new("saved");
    let u = d.open("pc");
    for i in 0..6 {
        let at = |p: &str| d.path(&format!("{i}{p}"));
        let (a, b) = (d.write(&format!("{i} was/a.md"), "1"), d.write(&format!("{i} was/b.md"), "two"));
        say(&u, &a, json!({"set": {"rating": 1, "round": i}}));
        say(&u, &b, json!({"set": {"rating": 2, "round": i}}));
        if seekore::sys::number_of(&a).is_none() {
            return;
        }
        let is = |n: u8| rows(&u, &format!("round:={i} rating:{n}"), "name").pop().and_then(|r| r.file).map(|f| (f.path, f.size));
        until("both are there", || is(1).is_some() && is(2).is_some());
        for (n, (from, to)) in [(&b, &at(" between")), (&a, &b), (&at(" between"), &a), (&at(" was"), &at(" is"))].into_iter().enumerate() {
            rename(from, to).unwrap();
            // Some of it is reported together, and some of it isn't.
            std::thread::sleep(Duration::from_millis(if n == i % 4 { 80 } else { 0 }));
        }
        until_is("they have changed places", (Some((at(" is/b.md"), 1)), Some((at(" is/a.md"), 3))), || (is(1), is(2)));
        d.write(&format!("{i} is/new"), "saved");
        rename(at(" is/a.md"), at(" is/old")).unwrap();
        until("it has another name", || is(2) == Some((at(" is/old"), 3)));
        rename(at(" is/new"), at(" is/a.md")).unwrap();
        fs::remove_file(at(" is/old")).unwrap();
        until_is("saved", (Some((at(" is/b.md"), 1)), Some((at(" is/a.md"), 5))), || (is(1), is(2)));
    }
    let first: Vec<String> = (0..6).map(|i| umodex::items::id_text(u.id_of(&d.path(&format!("{i} is/b.md"))).unwrap())).collect();
    drop(u);
    let log: String = fs::read_dir(d.0.join("logs/pc")).unwrap().flatten().map(|f| fs::read_to_string(f.path()).unwrap()).collect();
    for id in first {
        // Nobody had to look for that one: its size would be written down again then.
        let l: Vec<&str> = log.lines().filter(|l| l.contains(&id) && l.contains("\"size\"")).collect();
        assert_eq!(l.len(), 1, "{l:#?}");
    }
}

/// One goes to where nobody looks and comes back with the name of another one, together with the folder of both that has a new
/// name by then.
#[test]
fn out_and_back() {
    let d = Dir::new("back");
    let u = d.open("pc");
    for i in 0..4 {
        let at = |p: &str| d.path(&format!("{i}{p}"));
        let (a, b) = (d.write(&format!("{i} was/a.md"), "1"), d.write(&format!("{i} was/b.md"), "two"));
        if seekore::sys::number_of(&a).is_none() {
            return;
        }
        say(&u, &a, json!({"set": {"rating": 1, "round": i}}));
        say(&u, &b, json!({"set": {"rating": 2, "round": i}}));
        let is = |n: u8| rows(&u, &format!("round:={i} rating:{n}"), "name").pop().and_then(|r| r.file).map(|f| (f.path, f.size));
        until("both are there", || is(1).is_some() && is(2).is_some());
        let out = d.0.join("out");
        rename(&b, &out).unwrap();
        until("one is out", || is(2).is_none());
        rename(&a, &b).unwrap();
        rename(&out, &a).unwrap();
        rename(at(" was"), at(" is")).unwrap();
        until_is("back again", (Some((at(" is/b.md"), 1)), Some((at(" is/a.md"), 3))), || (is(1), is(2)));
    }
}

/// Each of many files gets the name of the next one: while somebody looks, while nobody does, and when the index is gone too.
#[test]
fn all_names_one_further() {
    let d = Dir::new("further");
    let n = 400;
    let at = |i: usize| d.path(&format!("row/img_{i:04}.txt"));
    let all: Vec<String> = (0..n).map(|i| d.write(&format!("row/img_{i:04}.txt"), &format!("{i:04}"))).collect();
    if seekore::sys::number_of(&all[0]).is_none() {
        return;
    }
    let mut u = d.open("pc");
    let about = u.about_all(&all.iter().map(|p| (p.as_str(), "")).collect::<Vec<_>>());
    let nr = |(a, i): (Result<Act, String>, usize)| Act { set: act(json!({"set": {"nr": i}})).set, ..a.unwrap() };
    u.say(about.into_iter().zip(0..).map(nr).collect()).unwrap();
    let right = |u: &Umodex, by: usize| {
        let r = u.search(umodex::ask::Ask::from("nr:*"), 0..n + 9).rows;
        let is = |r: &&umodex::results::Row| r.file.as_ref().is_some_and(|f| f.path == at(r.infos["nr"].as_u64().unwrap() as usize + by));
        (r.len(), r.iter().filter(is).count())
    };
    until_is("as they were", (n, n), || right(&u, 0));
    for (by, how) in ["somebody looks", "nobody looks", "the index is gone too"].into_iter().enumerate() {
        let further = || (0..n).rev().for_each(|i| rename(at(i + by), at(i + by + 1)).unwrap());
        if by == 0 {
            further();
        } else {
            drop(u);
            further();
            if by == 2 {
                fs::remove_dir_all(d.0.join("index-pc")).unwrap();
            }
            u = d.open("pc");
        }
        until_is(how, (n, n), || right(&u, by + 1));
    }
}

/// The same where nobody tells of changes, and the index looks for them again and again.
#[test]
#[cfg(unix)]
fn changed_places_unseen() {
    let p = Places(Dir::new("unseen"));
    let mut s = p.0.setup("pc");
    s.files.options.poll = Some(Duration::from_millis(50));
    let u = Umodex::open(s, |_| {}).unwrap();
    assert!(u.wait(Duration::from_secs(60)));
    if p.make(&u, "asked") {
        p.change("asked");
        until_is("asked", Places::want(), || p.seen(&u, "asked"));
    }
}

/// A file is changed, and is moved later while nobody is there to see it.
#[test]
fn changed_and_moved() {
    let d = Dir::new("changed");
    let (a, b) = (d.write("a.txt", "as it was"), d.write("b.txt", "never changed"));
    let u = d.open("pc");
    say(&u, &a, json!({"set": {"rating": 1}}));
    say(&u, &b, json!({"set": {"rating": 2}}));
    fs::write(&a, "it is longer now").unwrap();
    until("seen", || rows(&u, "rating:1", "name").iter().any(|r| r.file.as_ref().is_some_and(|f| f.size == 16)));
    drop(u);
    let log = || -> String { fs::read_dir(d.0.join("logs/pc")).unwrap().flatten().map(|f| fs::read_to_string(f.path()).unwrap()).collect() };
    let text = log();
    assert_eq!((text.matches("\"size\":16").count(), text.lines().count()), (1, 4), "{text}");
    // To another folder and with another name; where files have no numbers, only its old name helps.
    let to = if seekore::sys::number_of(&a).is_some() { "else/z.bin" } else { "else/a.txt" };
    fs::create_dir(d.path("else")).unwrap();
    rename(&a, d.path(to)).unwrap();
    let u = d.open("pc");
    until_is("found", vec![Some(d.path(to))], || rows(&u, "rating:1", "name").into_iter().map(|r| r.file.map(|f| f.path)).collect());
    // Changed and moved while nobody was there: only the number can tell, together with the time when the file was made,
    // which Android doesn't say.
    drop(u);
    if to != "else/a.txt" && text.contains("\"created\"") {
        fs::write(d.path(to), "and changed again").unwrap();
        rename(d.path(to), d.path("y.bin")).unwrap();
        let u = d.open("pc");
        until_is("by its number", vec![Some(d.path("y.bin"))], || rows(&u, "rating:1", "name").into_iter().map(|r| r.file.map(|f| f.path)).collect());
    }
}

/// When something is said about many files, their content is read afterwards, and noted only if it says something new.
#[test]
fn read_later() {
    let d = Dir::new("later");
    let hour = std::time::Duration::from_secs(3600);
    let old = |p: &str, ago: u32| fs::File::options().write(true).open(p).unwrap().set_modified(std::time::SystemTime::now() - hour * ago).unwrap();
    let files: Vec<String> = (0..40).map(|i| d.write(&format!("{i}.txt"), &format!("number {i}"))).collect();
    files.iter().for_each(|f| old(f, 9));
    let u = d.open("pc");
    let quick = |i: usize| u.state().items.list[i].of.as_ref().unwrap().quick.1.clone();
    let log = || -> String { fs::read_dir(d.0.join("logs/pc")).unwrap().flatten().map(|f| fs::read_to_string(f.path()).unwrap()).collect() };
    let acts = u.about_all(&files.iter().map(|f| (&f[..], "")).collect::<Vec<_>>());
    assert!(acts.iter().all(|a| a.as_ref().is_ok_and(|a| a.of.as_ref().is_some_and(|o| o.size.is_some() && o.quick.is_none()))));
    u.say(acts.into_iter().flatten().collect()).unwrap();
    until("all read", || (0..40).all(|i| quick(i).is_some()));
    assert_eq!(quick(7), umodex::anchor::quick(&files[7]).ok());
    assert_eq!(log().lines().count(), 81, "one line for each, and another one for its content");
    // Only touched: there is nothing to note. Something else in it, of the same size: there is, but not before a day is over.
    let before = quick(8);
    old(&files[7], 5);
    fs::write(&files[8], "number X").unwrap();
    old(&files[8], 5);
    let state = |i: usize| u.state().placed(i as u32).time;
    until("seen", || {
        [7, 8]
            .into_iter()
            .all(|i| std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs() as i64 - i64::from(state(i)) < 6 * 3600)
    });
    u.catch_up();
    assert_eq!((log().lines().count(), quick(8)), (81, before));
    drop(u);
    let text = log();
    let last = text.lines().last().unwrap();
    assert_eq!(text.lines().count(), 82, "at the end it is noted at once");
    assert!(last.contains("\"quick\"") && last.contains("\"size\":8") && !last.contains("\"file\""), "{last}");
}

/// Many things are said at once, of which some can't be.
#[test]
fn said_at_once() {
    let d = Dir::new("once");
    let files: Vec<String> = (0..200).map(|i| d.write(&format!("{i}.txt"), &i.to_string())).collect();
    let none = d.path("none.txt");
    let u = std::sync::Arc::new(d.open("pc"));
    let (out, got) = std::sync::mpsc::channel();
    let mut s = umodex::serve::Server::new(u.clone(), move |v| out.send(v).unwrap());
    let mut acts: Vec<Value> = files.iter().enumerate().map(|(i, f)| json!({"file": f, "set": {"nr": i}})).collect();
    acts.push(json!({"file": files[5], "part": "page=2", "set": {"nr": 2000}}));
    acts.push(json!({"file": files[5], "add": {"tag": "twice"}}));
    acts.push(json!({"file": none, "set": {"nr": 1000}}));
    acts.push(json!(7));
    s.line(&json!({"id": 1, "say": acts}).to_string());
    let a = got.recv().unwrap();
    assert_eq!(a["failed"], json!([{"act": 202, "why": format!("there is nothing at {none}")}, {"act": 203, "why": "an act is an object"}]));
    let ids = a["said"].as_array().unwrap();
    assert_eq!((ids.len(), &ids[202], &ids[203]), (204, &Value::Null, &Value::Null));
    assert_eq!(ids[5], ids[201], "the same file is the same item");
    assert_ne!(ids[5], ids[200], "and a page of it another one");
    assert_eq!(found(&u, "nr:5 #twice"), ["5.txt"]);
    assert_eq!(u.search("nr:*", 0..1).total, 201);
    s.line(&json!({"id": 2, "say": {"file": none, "set": {"nr": 1}}}).to_string());
    assert_eq!(got.recv().unwrap(), json!({"id": 2, "error": format!("there is nothing at {none}")}));
}

/// Two programs say something about the same new file at the same moment: it is one item, and has both.
#[test]
fn two_at_once() {
    let d = Dir::new("two");
    let u = d.open("pc");
    let start = std::sync::Barrier::new(2);
    for i in 0..20 {
        let f = d.write(&format!("{i}.txt"), &i.to_string());
        let say = |what: Value| {
            let mut a = act(what);
            a.of = u.about(&f).unwrap().of;
            // As if none of them had seen the item of the other one.
            a.item = Some(umodex::items::id_text(umodex::items::new_id(umodo_formats::time::now())));
            let mut song = act(json!({"item": umodex::items::id_text(umodex::items::new_id(5)), "is": "song"}));
            song.ties.insert("parent".into(), a.item.clone().unwrap().into());
            start.wait();
            u.say(vec![a, song]).unwrap()
        };
        let (a, b) = std::thread::scope(|s| {
            let a = s.spawn(|| say(json!({"set": {"rating": i}})));
            let b = say(json!({"set": {"year": 2000 + i}}));
            (a.join().unwrap(), b)
        });
        assert_eq!(a[0], b[0], "{i}");
        assert_eq!(u.id_of(&f).map(umodex::items::id_text), a[0]);
        assert_eq!(found(&u, &format!("rating:{i} year:{}", 2000 + i)), [format!("{i}.txt")]);
        assert_eq!(found(&u, &format!("@song p.rating:{i}")).len(), 2, "what is tied to it knows it too");
    }
    assert!(u.say(vec![act(json!({"item": "nothing", "set": {"rating": 1}}))]).is_err());
    assert!(u.say(vec![act(json!({"set": {"rating": 1}}))]).is_err());
}

/// Something is said about a page of a file, and not about the file.
#[test]
fn parts() {
    let d = Dir::new("parts");
    let a = d.write("report.pdf", "%PDF");
    let u = d.open("pc");
    let page = |v| {
        let v = umodex::serve::read_act(&u, &v).unwrap();
        u.say(vec![v.clone()]).unwrap();
        v.item.unwrap()
    };
    let id = page(json!({"file": a, "part": "page=3", "is": "place", "set": {"title": "The costs"}}));
    assert_eq!(page(json!({"file": a, "part": "page=3", "set": {"rating": 5}})), id, "the same page again");
    assert_ne!(page(json!({"file": a, "part": "page=4", "set": {"rating": 0}})), id);
    let r = rows(&u, "rating:5", "name");
    assert_eq!(
        r.iter().map(|r| (r.title.as_str(), r.file.is_some(), r.part.as_deref(), r.path.as_deref(), r.missing)).collect::<Vec<_>>(),
        [("The costs", false, Some("page=3"), Some(&a[..]), false)]
    );
    assert_eq!(umodex::export::row(&r[0]), json!({"file": a, "part": "page=3", "id": id, "item": "place", "title": "The costs", "infos": {"rating": 5}}));
    assert_eq!(u.id_of(&a), None, "the file itself is no item yet");
    // The file is its parent, whether it is an item or not.
    let both = ["report.pdf, page 4", "The costs"];
    let related = |by_rating: &[(&str, &[&str])]| {
        let always: [(&str, &[&str]); 9] = [
            ("parent(ext:pdf)", &both),
            ("parent(!#nothing) @place", &["The costs"]),
            ("parent(ext:txt)", &[]),
            // This is in its own title.
            ("parent(costs)", &[]),
            ("ancestor(whole:files) !@file", &both),
            ("child(@place)", &["report.pdf"]),
            ("child(rating:0..5) ext:pdf", &["report.pdf"]),
            ("descendant(rating:5) @file", &["report.pdf"]),
            ("sibling(rating:5) !@file", &["report.pdf, page 4"]),
        ];
        for (text, want) in always.iter().chain(by_rating) {
            assert_eq!(found(&u, text), *want, "{text}");
        }
        assert!(found(&u, "descendant(rating:5) @folder").contains(&"files".to_string()));
    };
    until("the index has it", || !found(&u, "ext:pdf @file").is_empty());
    related(&[("parent(rating:1)", &[])]);
    say(&u, &a, json!({"set": {"rating": 1}}));
    related(&[("parent(rating:1)", &both), ("parent(rating:2)", &[]), ("r.file.rating:1", &["report.pdf, page 4", "The costs", "files"])]);
    assert_eq!(found(&u, "rating:1..5"), ["The costs", "report.pdf"]);
    assert_ne!(u.id_of(&a), umodex::id(&id));
    // The file is its parent, without anybody having said so.
    assert_eq!(found(&u, "p.file.rating:1"), ["report.pdf, page 4", "The costs"]);
    assert_eq!(found(&u, "c.place.rating:5"), ["report.pdf"]);
    // Moved while nobody was there: the page isn't taken for the file.
    drop(u);
    fs::create_dir(d.path("else")).unwrap();
    rename(&a, d.path("else/report.pdf")).unwrap();
    let u = d.open("pc");
    until_is("found again", Some(d.path("else/report.pdf")), || rows(&u, "@place", "name")[0].path.clone().filter(|_| !rows(&u, "@place", "name")[0].missing));
    until_is("the file too", vec!["report.pdf".to_string()], || rows(&u, "rating:1", "name").into_iter().filter_map(|r| r.file).map(|f| f.name).collect());
    assert_eq!(found(&u, "p.file.rating:1"), ["report.pdf, page 4", "The costs"]);
    rename(d.path("else/report.pdf"), d.path("costs 2026.pdf")).unwrap();
    until_is("moved with it", Some(d.path("costs 2026.pdf")), || rows(&u, "@place", "name")[0].path.clone());
    fs::remove_file(d.path("costs 2026.pdf")).unwrap();
    until("gone with it", || rows(&u, "@place", "name")[0].missing);
}

#[test]
fn open_searches() {
    let d = Dir::new("live");
    let files: Vec<String> = (0..5).map(|i| d.write(&format!("{i}.txt"), &"x".repeat(i))).collect();
    let u = d.open("pc");
    let l = u.live("rating:>2", |_| {});
    assert_eq!(l.total(), 0);
    for (i, f) in files.iter().enumerate() {
        say(&u, f, json!({"set": {"rating": i}}));
    }
    until("two of them", || l.total() == 2);
    say(&u, &files[0], json!({"set": {"rating": 5}}));
    until("one more", || l.total() == 3);
    fs::remove_file(&files[4]).unwrap();
    rename(&files[3], d.path("three.txt")).unwrap();
    let names = || l.rows(0..10).into_iter().map(|r| (r.title, r.missing)).collect::<Vec<_>>();
    until_is("moved and missing", vec![("4.txt".to_string(), true), ("0.txt".to_string(), false), ("three.txt".to_string(), false)], names);
    // Something that is no file.
    u.say(vec![act(json!({"item": umodex::items::id_text(umodex::items::new_id(5)), "is": "person", "set": {"title": "Anna", "rating": 4}}))]).unwrap();
    until("a person", || names().contains(&("Anna".into(), false)));
    assert_eq!(found(&u, "anna"), ["Anna"]);
    assert_eq!(found(&u, "@person"), ["Anna"]);
}

#[test]
fn connected() {
    let d = Dir::new("ties");
    let (a, b) = (d.write("a.flac", "a"), d.write("b.flac", "b"));
    let u = d.open("pc");
    let album = umodex::items::id_text(umodex::items::new_id(5));
    let artist = umodex::items::id_text(umodex::items::new_id(6));
    u.say(vec![
        act(json!({"item": artist, "is": "artist", "set": {"title": "Nina Simone", "country": "US"}})),
        act(json!({"item": album, "is": "album", "set": {"title": "Pastel Blues", "year": 1965}, "ties": {"parent": [artist]}})),
    ])
    .unwrap();
    say(&u, &a, json!({"is": "song", "ties": {"parent": [album]}}));
    say(&u, &b, json!({"is": "song", "set": {"year": 1970}}));
    for (text, want) in [
        ("p(year:1965)", vec!["a.flac"]),
        ("parent(@album pastel)", vec!["a.flac"]),
        ("child(@song) @album", vec!["Pastel Blues"]),
        ("ancestor(country:US) @song", vec!["a.flac"]),
        ("@song =(p.album.year = 1965)", vec!["a.flac"]),
        ("@song =(p.album.p.artist.country = \"US\")", vec!["a.flac"]),
    ] {
        assert_eq!(found(&u, text), want, "{text}: {:?}", umodo_formats::query::parse(text));
    }
}

/// The lists of files aren't in memory while nobody needs them. What is known about things stays, and when somebody does, all is
/// as if they had always been there.
#[test]
fn without_lists() {
    let d = Dir::new("rest");
    let all: Vec<String> = (0..6).map(|n| d.write(&format!("Music/{n}.flac"), &"la".repeat(n + 1))).collect();
    let u = d.open("pc");
    for (n, p) in all.iter().enumerate() {
        say(&u, p, json!({"is": "song", "set": {"rating": n, "title": format!("Song {n}")}}));
    }
    let new = |title: &str| act(json!({"item": umodex::items::id_text(umodex::items::new_id(umodo_formats::time::now())), "is": "event", "set": {"title": title}}));
    u.say(vec![new("Lunch")]).unwrap();
    let things = |u: &Umodex, kind: &str| {
        let mut l: Vec<(String, Option<String>, Value)> = u.search(kind, 0..99).rows.into_iter().map(|r| (r.title, r.file.map(|f| f.path).or(r.path), json!(r.infos))).collect();
        l.sort_by(|a, b| a.0.cmp(&b.0));
        l
    };
    let (songs, one) = (things(&u, "@song"), u.row_of(&all[2]).unwrap());
    assert_eq!((songs.len(), things(&u, "@event").len()), (6, 1));
    // Not while somebody looks at something.
    let l = u.live("@file", |_| {});
    assert!(u.is_used() && !u.rest());
    drop(l);
    let w = u.files().watch(vec![d.path("Music")], || {});
    assert!(u.is_used() && !u.rest());
    drop(w);
    until("it can rest", || u.rest());
    assert!(u.is_resting());
    let lists = u.files().disks()[0].disk().about.journal.is_none();
    until("the lists are away", || lists || u.files().count() == 1);
    // It is the same that is known, whether as files or as things.
    assert_eq!(things(&u, "@song"), songs);
    let r = u.row_of(&all[2]).unwrap();
    assert_eq!((&r.title, &r.infos, r.id, r.missing), (&one.title, &one.infos, one.id, false));
    assert!(u.row_of(&d.path("Music/other.flac")).is_none());
    // Something can be said, also by others.
    u.say(vec![new("Dinner")]).unwrap();
    let mut a = act(json!({"set": {"rating": 9}}));
    a.item = one.id.map(umodex::items::id_text);
    u.say(vec![a]).unwrap();
    u.catch_up();
    assert!(u.is_resting());
    assert_eq!((things(&u, "@event").len(), u.row_of(&all[2]).unwrap().infos["rating"].clone()), (2, json!(9)));
    // Files go elsewhere, and others come.
    rename(&all[0], d.path("Zero.flac")).unwrap();
    fs::create_dir(d.path("Old")).unwrap();
    rename(d.path("Music"), d.path("Old/Music")).unwrap();
    d.write("Music/7.flac", "something else");
    fs::remove_file(d.path("Old/Music/5.flac")).unwrap();
    std::thread::sleep(Duration::from_millis(50));
    assert!(u.is_resting());
    u.wake(Duration::from_secs(20));
    assert!(!u.is_resting() && !u.files().is_used());
    let at = |u: &Umodex, n: usize| rows(u, &format!("@song title:\"Song {n}\""), "name").into_iter().filter_map(|r| r.file).map(|f| f.path).next();
    until_is("all are found again", vec![Some(d.path("Zero.flac")), Some(d.path("Old/Music/1.flac")), Some(d.path("Old/Music/4.flac")), None], || [0, 1, 4, 5].map(|n| at(&u, n)).to_vec());
    until("files that came meanwhile", || found(&u, "ext:flac").len() == 6);
    assert_eq!(rows(&u, "@song rating:9", "name")[0].title, "Song 2");
    // Whoever speaks of a file needs the lists, and gets them.
    until("it can rest again", || u.rest());
    let id = u.about(&d.path("Old/Music/1.flac")).unwrap().item.unwrap();
    assert!(!u.is_resting());
    assert_eq!(Some(id), u.id_of(&d.path("Old/Music/1.flac")).map(umodex::items::id_text));
    // It ends while it rests, and nothing is lost.
    until("it can rest once more", || u.rest());
    u.say(vec![new("Breakfast")]).unwrap();
    drop(u);
    let u = d.open("pc");
    assert_eq!(things(&u, "@event").len(), 3);
    until_is("all are where they were", vec![Some(d.path("Zero.flac")), Some(d.path("Old/Music/1.flac"))], || [0, 1].map(|n| at(&u, n)).to_vec());
}
