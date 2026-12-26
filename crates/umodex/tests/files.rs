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
