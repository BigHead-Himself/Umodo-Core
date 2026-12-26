//! Files that are items: what is said about them stays with them, whatever happens to the files.

mod common;
use common::{Dir, act, found, rows, say, until, until_is};
use serde_json::json;
use std::fs;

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
    let at = |u: &umodex::Umodex, text: &str| rows(u, text, "name").into_iter().filter_map(|r| r.file).map(|f| f.path.trim_end_matches('/').to_string()).collect::<Vec<_>>();
    // Renamed.
    fs::rename(&a, d.path("one/new name.txt")).unwrap();
    until("renamed", || at(&u, "rating:4") == [d.path("one/new name.txt")]);
    // Into another folder.
    fs::create_dir(d.path("two")).unwrap();
    fs::rename(d.path("one/new name.txt"), d.path("two/c.txt")).unwrap();
    until("moved", || at(&u, "rating:4") == [d.path("two/c.txt")]);
    // The folder of another one.
    fs::rename(d.path("one"), d.path("two/one")).unwrap();
    until("with its folder", || at(&u, "rating:2") == [d.path("two/one/sub/b.txt")] && at(&u, "rating:1") == [d.path("two/one")]);
    // Written anew by a program that puts another file in its place.
    d.write("two/tmp", "longer than it was");
    fs::rename(d.path("two/tmp"), d.path("two/c.txt")).unwrap();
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
    fs::rename(&a, d.path("else/z.bin")).unwrap();
    d.write("else/2/b.txt", "wax");
    fs::copy(&b, d.path("else/b.txt")).unwrap();
    fs::remove_file(&b).unwrap();
    fs::rename(d.path("folder"), d.path("else/folder")).unwrap();
    let u = d.open("pc");
    let at = |text: &str| rows(&u, text, "name").into_iter().map(|r| r.file.map(|f| f.path)).collect::<Vec<_>>();
    let numbered = seekore::sys::number_of(&d.path("else/z.bin")).is_some();
    if numbered {
        until("by its number", || at("rating:1") == [Some(d.path("else/z.bin"))]);
    }
    until("by name and content", || at("rating:2") == [Some(d.path("else/b.txt"))]);
    until("in its folder", || at("rating:3") == [Some(d.path("else/folder/c.txt"))]);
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
    let t = umodex::anchor::target(&a).unwrap();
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
        let t = umodex::anchor::target(like).unwrap();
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

/// A file with infos takes the place of another one with infos.
#[test]
fn one_over_another() {
    let d = Dir::new("over");
    let (a, b) = (d.write("a.txt", "first"), d.write("b.txt", "second one"));
    let u = d.open("pc");
    say(&u, &a, json!({"set": {"rating": 1}}));
    say(&u, &b, json!({"set": {"rating": 2}}));
    let (x, y) = (u.id_of(&a), u.id_of(&b));
    fs::rename(&b, &a).unwrap();
    let seen = |u: &umodex::Umodex| rows(u, "rating:1..2", "rating").into_iter().map(|r| (r.missing, r.file.map(|f| f.path))).collect::<Vec<_>>();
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
        fs::rename(d.path("tmp"), &a).unwrap();
        until("another file", || rows(&u, "rating:2", "name").iter().any(|r| r.file.as_ref().is_some_and(|f| f.size == 5)));
        assert_eq!(seen(&u), want);
        fs::rename(&a, &b).unwrap();
        until_is("back", vec![(true, None), (false, Some(b.clone()))], || seen(&u));
        d.write("a.txt", "first");
        until_is("both", vec![(false, Some(a.clone())), (false, Some(b.clone()))], || seen(&u));
        assert_eq!((u.id_of(&a), u.id_of(&b)), (x, y));
    } else {
        // Where files have no numbers, nobody can know that it isn't a new one.
        until("the first one", || seen(&u).contains(&(false, Some(a.clone()))));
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
    fs::rename(&a, d.path(to)).unwrap();
    let u = d.open("pc");
    until_is("found", vec![Some(d.path(to))], || rows(&u, "rating:1", "name").into_iter().map(|r| r.file.map(|f| f.path)).collect());
    // Changed and moved while nobody was there: only the number can tell, together with the time when the file was made,
    // which Android doesn't say.
    drop(u);
    if to != "else/a.txt" && text.contains("\"created\"") {
        fs::write(d.path(to), "and changed again").unwrap();
        fs::rename(d.path(to), d.path("y.bin")).unwrap();
        let u = d.open("pc");
        until_is("by its number", vec![Some(d.path("y.bin"))], || rows(&u, "rating:1", "name").into_iter().map(|r| r.file.map(|f| f.path)).collect());
    }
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
    assert_eq!(r.iter().map(|r| (r.title.as_str(), r.file.is_some(), r.part.as_deref(), r.path.as_deref(), r.missing)).collect::<Vec<_>>(), [("The costs", false, Some("page=3"), Some(&a[..]), false)]);
    assert_eq!(umodex::export::row(&r[0]), json!({"file": a, "part": "page=3", "id": id, "item": "place", "title": "The costs", "infos": {"rating": 5}}));
    assert_eq!(u.id_of(&a), None, "the file itself is no item yet");
    say(&u, &a, json!({"set": {"rating": 1}}));
    assert_eq!(found(&u, "rating:1..5"), ["The costs", "report.pdf"]);
    assert_ne!(u.id_of(&a), umodex::id(&id));
    // The file is its parent, without anybody having said so.
    assert_eq!(found(&u, "p.file.rating:1"), ["report.pdf, page 4", "The costs"]);
    assert_eq!(found(&u, "c.place.rating:5"), ["report.pdf"]);
    // Moved while nobody was there: the page isn't taken for the file.
    drop(u);
    fs::create_dir(d.path("else")).unwrap();
    fs::rename(&a, d.path("else/report.pdf")).unwrap();
    let u = d.open("pc");
    until_is("found again", Some(d.path("else/report.pdf")), || rows(&u, "@place", "name")[0].path.clone().filter(|_| !rows(&u, "@place", "name")[0].missing));
    until_is("the file too", vec!["report.pdf".to_string()], || rows(&u, "rating:1", "name").into_iter().filter_map(|r| r.file).map(|f| f.name).collect());
    assert_eq!(found(&u, "p.file.rating:1"), ["report.pdf, page 4", "The costs"]);
    fs::rename(d.path("else/report.pdf"), d.path("costs 2026.pdf")).unwrap();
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
    fs::rename(&files[3], d.path("three.txt")).unwrap();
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
    u.say(vec![act(json!({"item": artist, "is": "artist", "set": {"title": "Nina Simone", "country": "US"}})), act(json!({"item": album, "is": "album", "set": {"title": "Pastel Blues", "year": 1965}, "ties": {"parent": [artist]}}))]).unwrap();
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
