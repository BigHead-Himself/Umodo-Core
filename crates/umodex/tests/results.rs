//! Results in order, in groups and in bundles, with infos of what they are connected with.

mod common;

use common::*;
use serde_json::{Value, json};
use std::fs;
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use umodex::ask::Ask;
use umodex::export;
use umodex::items::{id_text, new_id};
use umodex::results::{Group, Page, Row};
use umodex::{Setup, Umodex};
use umodo_formats::arrange::What;

/// What a file and an album are connected with: the folder, what is in it, and what somebody has said.
#[test]
fn what_things_are_linked_with() {
    use umodo_formats::query::Relation::*;
    let d = Dir::new("linked");
    let u = music(&d);
    let said = |what: &str, most: usize| -> Vec<(umodo_formats::query::Relation, String)> { u.linked(what, most).into_iter().map(|(r, x)| (r, if x.title.is_empty() { x.file.map_or(String::new(), |f| f.name) } else { x.title })).collect() };
    let song = said(&d.path("music/So What.flac"), 100);
    assert!(song.contains(&(Parent, "Kind of Blue".into())) && song.contains(&(Parent, "music".into())) && song.len() == 2, "{song:?}");
    let album = u.search("@album \"Kind of Blue\"", 0..1).rows[0].id.map(id_text).unwrap();
    let l = said(&album, 100);
    assert_eq!(l.iter().filter(|x| x.0 == Child).map(|x| x.1.as_str()).collect::<Vec<_>>(), ["All Blues", "Blue in Green", "Freddie Freeloader", "So What"]);
    assert!(l.contains(&(Parent, "Miles Davis".into())), "{l:?}");
    let folder = said(&d.path("notes"), 2);
    assert_eq!(folder.iter().filter(|x| x.0 == Child).map(|x| x.1.as_str()).collect::<Vec<_>>(), ["a.txt", "b.txt"], "so many and no more");
    assert_eq!(said("C:/this/is/not/there.txt", 9), []);
}

/// Two artists, three albums, eight songs that are files, one that isn't, and some files about which nothing was said.
fn music(d: &Dir) -> Umodex {
    let u = d.open("pc");
    let new = |t: i64| id_text(new_id(t));
    let (nina, miles, pastel, wild, blue) = (new(1), new(2), new(3), new(4), new(5));
    let mut acts = vec![
        act(json!({"item": nina, "is": "artist", "set": {"title": "Nina Simone", "country": "US", "genre": ["jazz", "soul"], "birth year": 1933}})),
        act(json!({"item": miles, "is": "artist", "set": {"title": "Miles Davis", "country": "US", "genre": "jazz", "birth year": 1926}})),
        act(json!({"item": pastel, "is": "album", "set": {"title": "Pastel Blues", "year": 1965}, "ties": {"parent": [nina]}})),
        act(json!({"item": wild, "is": "album", "set": {"title": "Wild Is the Wind", "year": 1966}, "ties": {"parent": [nina]}})),
        act(json!({"item": blue, "is": "album", "set": {"title": "Kind of Blue", "year": 1959}, "ties": {"parent": [miles]}})),
        act(
            json!({"item": new(6), "is": "song", "set": {"title": "Blue in Green", "rating": 4.5, "length": {"duration": "5m37s"}}, "ties": {"parent": [blue]}}),
        ),
    ];
    // Name, album, rating, length, tags, when it was added.
    let songs: [(&str, &str, Option<f64>, &str, &[&str], &str); 8] = [
        ("Sinnerman", &pastel, Some(5.0), "10m22s", &["live", "mood/dark"], "2026-01-05"),
        ("Be My Husband", &pastel, Some(3.0), "3m22s", &["mood/dark"], "2026-01-25"),
        ("Strange Fruit", &pastel, Some(4.0), "3m29s", &["mood"], "2026-02-01"),
        ("Lilac Wine", &wild, Some(4.0), "4m13s", &[], "2026-02-14"),
        ("Four Women", &wild, None, "4m26s", &["live"], "2026-02-28"),
        ("So What", &blue, Some(4.5), "9m22s", &["Live"], "2025-12-31"),
        ("Freddie Freeloader", &blue, Some(3.0), "9m46s", &[], "2026-01-01"),
        ("All Blues", &blue, None, "11m33s", &[], "2024-07-01"),
    ];
    for (i, (name, album, rating, length, tags, added)) in songs.into_iter().enumerate() {
        let p = d.write(&format!("music/{name}.flac"), &"x".repeat((i + 1) * 100));
        until(name, || u.files().with(|disks| umodex::bind::disk_of(disks, &p).and_then(|x| x.at_path(&p)).is_some()));
        let mut a = u.about(&p).unwrap();
        let mut set = json!({"title": name, "length": {"duration": length}, "added": added});
        if let Some(r) = rating {
            set["rating"] = umodo_formats::value::number(r);
        }
        let w = act(json!({"is": "song", "set": set, "add": {"tag": tags}, "ties": {"parent": [album]}}));
        (a.r#is, a.set, a.add, a.ties) = (w.r#is, w.set, w.add, w.ties);
        acts.push(a);
    }
    u.say(acts).unwrap();
    for (n, size) in [("a.txt", 10), ("b.txt", 2000), ("c.md", 30)] {
        d.write(&format!("notes/{n}"), &"y".repeat(size));
    }
    until("the notes", || found(&u, "ext:txt|ext:md").len() == 3);
    u
}

fn get(u: &Umodex, find: &str, sort: &str, group: &str, show: &str) -> Page {
    let ask = Ask::from(find).sort(sort).unwrap().group(group).unwrap().show(show).unwrap();
    u.search(ask, 0..1000)
}

fn titles(p: &Page) -> Vec<&str> {
    p.rows.iter().map(|r| r.title.as_str()).collect()
}

/// "jazz 3[1959 3]"
fn groups(l: &[Group]) -> String {
    l.iter()
        .map(|g| {
            format!(
                "{} {}{}",
                if g.title.is_empty() { "-" } else { &g.title },
                g.count,
                if g.groups.is_empty() { String::new() } else { format!("[{}]", groups(&g.groups)) }
            )
        })
        .collect::<Vec<_>>()
        .join(", ")
}

/// What an info bundle has: its title and how many.
fn bundles(p: &Page) -> String {
    p.rows.iter().map(|r| format!("{} {}", r.title, r.infos["count"])).collect::<Vec<_>>().join(", ")
}

#[test]
fn in_order() {
    let d = Dir::new("order");
    let u = music(&d);
    let sorted = |by: &str| titles(&get(&u, "@song", by, "", "")).into_iter().map(str::to_string).collect::<Vec<_>>();
    // Without a rating they come last, both ways, and those with the same stand by their names.
    assert_eq!(
        sorted("rating desc"),
        ["Sinnerman", "Blue in Green", "So What", "Lilac Wine", "Strange Fruit", "Be My Husband", "Freddie Freeloader", "All Blues", "Four Women"]
    );
    assert_eq!(
        sorted("rating"),
        ["Be My Husband", "Freddie Freeloader", "Lilac Wine", "Strange Fruit", "Blue in Green", "So What", "Sinnerman", "All Blues", "Four Women"]
    );
    assert_eq!(
        sorted("length"),
        ["Be My Husband", "Strange Fruit", "Lilac Wine", "Four Women", "Blue in Green", "So What", "Freddie Freeloader", "Sinnerman", "All Blues"]
    );
    assert_eq!(
        sorted("p.album.year; rating desc"),
        ["Blue in Green", "So What", "Freddie Freeloader", "All Blues", "Sinnerman", "Strange Fruit", "Be My Husband", "Lilac Wine", "Four Women"]
    );
    assert_eq!(sorted("p.album.p.artist.birth year desc; =rating * 10 desc; title desc")[..4], ["Sinnerman", "Strange Fruit", "Lilac Wine", "Be My Husband"]);
    assert_eq!(sorted("added by month desc; title")[..3], ["Four Women", "Lilac Wine", "Strange Fruit"]);
    // By something that the index knows, with others in front.
    let p = get(&u, "", "rating desc; size desc", "", "");
    assert_eq!(titles(&p)[..7], ["Sinnerman", "So What", "Blue in Green", "Lilac Wine", "Strange Fruit", "Freddie Freeloader", "Be My Husband"]);
    let rest: Vec<&str> = titles(&p).into_iter().filter(|t| t.contains('.')).collect();
    assert_eq!(rest, ["b.txt", "c.md", "a.txt"]);
    let p = get(&u, "@file", "size desc", "", "");
    assert_eq!(titles(&p)[..4], ["b.txt", "All Blues", "Freddie Freeloader", "So What"]);
    // Rows from the middle of the list are the same ones.
    // Android may say a moment later when a folder was changed.
    let which = |by: &str, r| u.search(Ask::from("").sort(by).unwrap(), r).rows.into_iter().map(|r| (r.title, r.file.map(|f| f.path))).collect::<Vec<_>>();
    for by in ["rating desc", "size desc", "p.album.year", "name", "rating; size desc"] {
        let all = which(by, 0..1000);
        for i in 0..all.len() {
            assert_eq!(which(by, i..i + 3), all[i..all.len().min(i + 3)], "{by} {i}");
        }
    }
    // The first ones of an order.
    let p = get(&u, "@song count:2", "rating desc", "", "");
    assert_eq!((titles(&p), p.total), (vec!["Sinnerman", "Blue in Green"], 2));
    let p = get(&u, "@song count:2", "p.album.year desc; title", "", "");
    assert_eq!(titles(&p), ["Four Women", "Lilac Wine"]);
}

#[test]
fn in_groups() {
    let d = Dir::new("groups");
    let u = music(&d);
    let of = |find: &str, sort: &str, group: &str| groups(&get(&u, find, sort, group, "").groups);
    assert_eq!(of("@song", "", "rating desc"), "5 1, 4.5 2, 4 2, 3 2, - 2");
    assert_eq!(of("@song", "", "p.album"), "Kind of Blue 4, Pastel Blues 3, Wild Is the Wind 2");
    assert_eq!(of("@song", "", "p.album.year by decade; rating by 2"), "1950 4[2..4 1, 4..6 2, - 1], 1960 5[2..4 1, 4..6 3, - 1]");
    // A song of an artist with two genres is in both.
    let p = get(&u, "@song", "title", "p.album.p.artist.genre", "");
    assert_eq!((groups(&p.groups), p.total), ("jazz 9, soul 5".into(), 14));
    assert_eq!(titles(&p)[9..], ["Be My Husband", "Four Women", "Lilac Wine", "Sinnerman", "Strange Fruit"]);
    assert_eq!(of("@song", "", "added by month"), "2024-07 1, 2025-12 1, 2026-01 3, 2026-02 3, - 1");
    assert_eq!(of("@file", "", "ext"), "flac 8, md 1, txt 2");
    assert_eq!(of("@song", "", "title by letter"), "A 1, B 2, F 2, L 1, S 3");
    assert_eq!(of("@artist", "", "genre; country"), "jazz 2[US 2], soul 1[US 1]");
    assert_eq!(of("ext:txt", "", "p.folder"), "notes 2");
    // Where groups begin is a place in the list.
    let p = get(&u, "@song", "title", "rating", "");
    for g in p.groups.iter() {
        for r in &p.rows[g.start..g.start + g.count] {
            assert_eq!(r.infos.get("rating").cloned().unwrap_or(Value::Null), g.value);
        }
    }
}

/// The disk says at once when a file was changed, and a formula in the slow way: both have to lead to the same groups.
#[test]
fn in_groups_of_times() {
    let d = Dir::new("times");
    let u = d.open("pc");
    for n in 0..120u64 {
        let p = d.write(&format!("{n}.txt"), "x");
        // A day and some minutes from one to the next, over the years: near midnight too, wherever this runs.
        let t = std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_600_000_000 + n * (86_400 * (1 + n / 12) + 740));
        fs::File::options().write(true).open(&p).unwrap().set_modified(t).unwrap();
    }
    let of = |group: &str| {
        let p = get(&u, "ext:txt", "title", group, "");
        (p.groups.iter().map(|g| (g.title.clone(), g.value.clone(), g.to.clone(), g.start, g.count)).collect::<Vec<_>>(), titles(&p).join(","))
    };
    let of_years = || of("modified by year").0.iter().map(|g| (g.0.clone(), g.4)).collect::<Vec<_>>();
    until("the times", || of_years().iter().map(|y| y.1).sum::<usize>() == 120 && !of_years().iter().any(|y| y.0 > "2025".into()));
    for step in ["hour", "day", "3 days", "week", "2 weeks", "month", "quarter", "year", "decade"] {
        let (a, b) = (of(&format!("modified by {step}")), of(&format!("=modified by {step}")));
        assert!(!a.0.is_empty() && a.0.iter().map(|g| g.4).sum::<usize>() == 120, "{step}: {a:?}");
        assert_eq!(a, b, "{step}");
    }
}

#[test]
fn shown() {
    let d = Dir::new("shown");
    let u = music(&d);
    let p = get(&u, "sinnerman", "", "", "rating; p.album; p.album.p.artist.genre; =round(length / 1m); size; p.album.nothing; p.folder; s.song");
    let i = &p.rows[0].infos;
    assert_eq!(i["rating"], 5);
    assert_eq!(i["p.album"]["title"], "Pastel Blues");
    assert_eq!(i["p.album.p.artist.genre"], json!(["jazz", "soul"]));
    assert_eq!(i["=round(length / 1m)"], 10);
    assert_eq!(i["size"], 100);
    assert!(i.get("p.album.nothing").is_none());
    assert_eq!(i["p.folder"], json!({"file": d.path("music")}));
    // What lies in the same folder is beside it.
    assert_eq!(i["s.song"].as_array().unwrap().len(), 7);
    // Without a list, all of its own.
    let r = &get(&u, "sinnerman", "", "", "").rows[0];
    assert_eq!(r.infos["tag"], json!(["live", "mood/dark"]));
    assert_eq!((r.kind.as_str(), r.infos["added"].as_str()), ("song", Some("2026-01-05")));
}

/// What infos add up to is asked for without rows.
#[test]
fn numbers_of_all_that_is_found() {
    let d = Dir::new("numbers");
    let u = music(&d);
    let of = |find: &str, group: &str, info: &str, sum: bool| {
        let n = u.live(Ask::from(find).group(group).unwrap(), |_| {}).numbers(&What::read(info).unwrap(), sum);
        (n.all.iter().sum::<f64>(), n.have)
    };
    // Eight songs of 100 to 800 bytes, and three notes.
    assert_eq!(of("@file", "", "size", false), (3600.0 + 2040.0, 11));
    assert_eq!(of("@file", "", "size", true), (3600.0 + 2040.0, 11));
    // Folders hold what is in them, and that counts once.
    let all = of("", "", "size", true);
    assert_eq!((all.0, of("in:music", "", "size", true).0, of("@folder music", "", "size", true).0), (5640.0, 3600.0, 3600.0));
    assert!(of("", "", "size", false).0 > 2.0 * 5640.0);
    // Only so many of them.
    assert_eq!(of("@file count:2 in:notes", "", "size", true), (2010.0, 2));
    // What somebody said, also about a song that is no file; in two groups, something still counts once.
    assert_eq!(of("@song", "", "rating", false), (5.0 + 3.0 + 4.0 + 4.0 + 4.5 + 3.0 + 4.5, 7));
    assert_eq!(of("@song", "tag", "rating", false), (28.0, 7));
    assert_eq!(of("", "", "rating", false), (28.0, 7));
    assert_eq!(of("@song p.album.year:<1960", "", "length", true).0, 337.0 + 562.0 + 586.0 + 693.0);
    // How many have one at all.
    assert_eq!([of("@song", "", "tag", false).1, of("", "", "ext", false).1, of("@file", "", "modified", false).1, of("@file", "", "path", false).1], [5, 11, 11, 11]);
    assert_eq!(of("@song", "", "=rating * 2", false), (56.0, 7));
}

#[test]
fn infos_as_items() {
    let d = Dir::new("bundles");
    let u = music(&d);
    let of = |find: &str| bundles(&u.search(find, 0..1000));
    assert_eq!(of("@rating"), "3 2, 4 2, 4.5 2, 5 1");
    assert_eq!(of("@ratings"), "3 2, 4 2, 4.5 2, 5 1");
    assert_eq!(of("@rating aggregate(1)"), "3..4 2, 4..5 4, 5..6 1");
    assert_eq!(of("@rating range(>4)"), "4.5 2, 5 1");
    assert_eq!(of("@rating aggregate(1) range(>4)"), "4..5 2, 5..6 1");
    assert_eq!(of("@rating rating:>4"), "4.5 2, 5 1");
    // Of those that have a tag, or a parent that fits.
    assert_eq!(of("@rating #live"), "4.5 1, 5 1");
    assert_eq!(of("@rating parent(tag:live)"), "4.5 1, 5 1");
    assert_eq!(of("@rating p.album.year:1965"), "3 1, 4 1, 5 1");
    assert_eq!(of("@genre"), "jazz 2, soul 1");
    assert_eq!(of("@genre so"), "soul 1");
    assert_eq!(of("@added aggregate(month)"), "2024-07 1, 2025-12 1, 2026-01 3, 2026-02 3");
    assert_eq!(of("@added aggregate(year)"), "2024 1, 2025 1, 2026 6");
    // Tags have those above them, written in any way.
    assert_eq!(of("@tag"), "live 3, mood 3, mood/dark 2".replace("live", &u.search("@tag live", 0..1).rows[0].title));
    assert_eq!(of("@tag dark"), "mood/dark 2");
    assert_eq!(of("@tag @song p.album.year:<1960"), "Live 1");
    // Of files, whether they are items or not.
    assert_eq!(of("@ext"), "flac 8, md 1, txt 2");
    assert_eq!(of("@ext in:notes"), "md 1, txt 2");
    assert_eq!(of("@ext size:>500"), "flac 3, txt 1");
    assert_eq!(of("@size aggregate(1000) @file"), "0..1000 10, 2000..3000 1");
    assert_eq!(of("@kind"), "album 3, artist 2, song 9");
    // A kind that there is, is no info.
    assert_eq!(found(&u, "@album"), ["Kind of Blue", "Pastel Blues", "Wild Is the Wind"]);
    // They can be sorted and grouped, and know the infos of what they belong to.
    let p = get(&u, "@rating", "count desc; value desc", "", "count; p.album; p.song.title");
    assert_eq!(titles(&p), ["4.5", "4", "3", "5"]);
    assert_eq!(p.rows[3].infos["p.song.title"], "Sinnerman");
    assert_eq!(p.rows[3].kind, "rating");
}

#[test]
fn many_values_get_steps() {
    let d = Dir::new("steps");
    let u = d.open("pc");
    let acts = (0..1000).map(|i| act(json!({"item": id_text(new_id(i + 1)), "is": "step", "set": {"title": format!("n{i}"), "progress": i as f64 / 1000.0, "seen": umodo_formats::time::utc_text(i * 86_400_000_000 + 43_200_000_000)}}))).collect();
    u.say(acts).unwrap();
    let p = u.search("@progress", 0..1000);
    assert_eq!((p.total, p.step.map(|s| s.to_string())), (100, Some("0.01".into())));
    assert_eq!((p.rows[1].title.as_str(), &p.rows[1].infos["count"]), ("0.01..0.02", &json!(10)));
    assert_eq!(p.rows.iter().map(|r| r.infos["count"].as_u64().unwrap()).sum::<u64>(), 1000);
    assert_eq!(u.search("@progress aggregate(off)", 0..5).total, 1000);
    assert_eq!(u.search("@progress progress:<0.05", 0..5).total, 50);
    let p = u.search("@seen", 0..1000);
    assert_eq!((p.total, p.step.map(|s| s.to_string())), (33, Some("month".into())));
    assert_eq!(p.rows[0].title, "1970-01");
}

#[test]
fn infos_themselves() {
    let d = Dir::new("infos");
    let u = music(&d);
    let p = u.search("@info of:song", 0..1000);
    assert_eq!(titles(&p), ["added", "length", "rating", "tag", "title"]);
    let r = &p.rows[2];
    assert_eq!(
        (r.kind.as_str(), &r.infos["count"], &r.infos["type"], &r.infos["of"], &r.infos["depth"]),
        ("info", &json!(7), &json!("number"), &json!(["song"]), &json!(1))
    );
    let two = u.search("@info of:song depth:<=3", 0..1000);
    let paths: Vec<&str> = two.rows.iter().map(|r| r.infos["path"].as_str().unwrap()).collect();
    assert!(["p.album.year", "p.album.p.artist.genre", "p.album.p.artist.birth year", "rating"].iter().all(|p| paths.contains(p)), "{paths:?}");
    assert!(!paths.iter().any(|p| p.contains("c.")), "{paths:?}");
    let one = two.rows.iter().find(|r| r.infos["path"] == "p.album.p.artist.genre").unwrap();
    assert_eq!((one.title.as_str(), &one.infos["depth"], &one.infos["lineage"]), ("genre", &json!(3), &json!("↑ Album ↑ Artist ~ Genre")));
    assert!(u.search("@info of:song depth:3 genre", 0..10).rows.iter().any(|r| r.title.ends_with("genre")));
    assert_eq!(u.search("@info of:song type:duration", 0..10).total, 1);
    // What every file has.
    assert!(u.search("@info of:file", 0..100).rows.iter().any(|r| r.title == "modified"));
}

#[test]
fn twins() {
    let d = Dir::new("twins");
    let u = music(&d);
    let of = |find: &str| {
        let mut l: Vec<String> = titles(&get(&u, find, "title", "", "")).into_iter().map(str::to_string).collect();
        l.sort();
        l
    };
    assert_eq!(of("@song dupe:rating"), ["Be My Husband", "Blue in Green", "Freddie Freeloader", "Lilac Wine", "So What", "Strange Fruit"]);
    assert_eq!(of("@song unique:rating"), ["Sinnerman"]);
    assert_eq!(of("@song distinct:rating"), ["Be My Husband", "Blue in Green", "Lilac Wine", "Sinnerman"]);
    assert_eq!(of("@song unique:p.album"), Vec::<String>::new());
    d.write("notes/deep/a.txt", "other");
    until("another a.txt", || found(&u, "a.txt").len() == 2);
    assert_eq!(of("dupe:name"), ["a.txt", "a.txt"]);
}

#[test]
fn saved_searches() {
    let d = Dir::new("saved");
    let u = music(&d);
    d.write("Best.seek", r##"{
        "umodo": "seek/1", "title": "Best",
        "search": {"find": "@song rating:>3 | @file", "in": ["music"], "filters": [{"filter": "Live", "find": "#live", "on": true}, {"filter": "Off", "find": "nothing"}], "limit": 5},
        "show": ["rating", {"info": "p.album.p.artist", "title": "Artist"}],
        "view": {"sort": ["rating desc", "title"], "group": ["p.album.p.artist"]}
    }"##);
    let ask = u.saved(&d.path("Best.seek")).unwrap();
    assert!(ask.find.contains(&d.path("music")), "{}", ask.find);
    let p = u.search(ask.clone(), 0..100);
    assert_eq!((titles(&p), groups(&p.groups).as_str()), (vec!["So What", "Sinnerman", "Four Women"], "Miles Davis 1, Nina Simone 2"));
    assert_eq!(p.rows[0].infos["p.album.p.artist"]["title"], "Miles Davis");
    // As files.
    let csv = export::csv(&ask, &p);
    assert_eq!(csv.lines().next(), Some("title,path,rating,p.album.p.artist"));
    assert_eq!(csv.lines().nth(2).unwrap(), format!("Sinnerman,{},5,Nina Simone", d.path("music/Sinnerman.flac")));
    let got = export::got(&ask, Some("Best.seek"), &p);
    let r = umodo_formats::registry::check(&got, Some("Best.got"));
    assert!(r.problems.is_empty(), "{:?}\n{got}", r.problems);
    assert!(u.saved(&d.path("music/Sinnerman.flac")).is_err());
}

#[test]
fn open_and_in_order() {
    let d = Dir::new("open");
    let u = music(&d);
    let told = Arc::new(AtomicUsize::new(0));
    let t = told.clone();
    let l = u.live(Ask::from("@song").sort("rating desc").unwrap().group("rating by 1 desc").unwrap(), move |_| {
        t.fetch_add(1, Relaxed);
    });
    let see = || {
        let p = l.page(0..3);
        (groups(&p.groups), titles(&p).join(","))
    };
    assert_eq!(see(), ("5..6 1, 4..5 4, 3..4 2, - 2".into(), "Sinnerman,Blue in Green,So What".into()));
    let before = told.load(Relaxed);
    say(&u, &d.path("music/All Blues.flac"), json!({"set": {"rating": 5}}));
    until_is("one more in the first group", ("5..6 2, 4..5 4, 3..4 2, - 1".into(), "All Blues,Sinnerman,Blue in Green".into()), see);
    until("told of it", || told.load(Relaxed) > before);
    // Rows know that they are items.
    let r: Row = l.page(0..1).rows.remove(0);
    assert_eq!((r.kind.as_str(), r.id.is_some(), &r.infos["rating"], r.file.is_some()), ("song", true, &json!(5), true));
    // A file that is only deleted is missing at once, and nothing has to be said for that.
    let one = u.live("@song sinner", |_| {});
    assert_eq!(one.page(0..9).rows.iter().map(|r| r.missing).collect::<Vec<_>>(), [false]);
    let before = told.load(Relaxed);
    fs::remove_file(d.path("music/Sinnerman.flac")).unwrap();
    until_is("missing", vec![(true, None)], || one.page(0..9).rows.iter().map(|r| (r.missing, r.file.clone())).collect());
    until("told", || told.load(Relaxed) > before);
    // Infos as items, open, until there are things of that kind.
    let r = u.live("@rating", |_| {});
    assert_eq!(bundles(&r.page(0..9)), "3 2, 4 2, 4.5 2, 5 2");
    say(&u, &d.path("music/So What.flac"), json!({"set": {"rating": 1}}));
    until_is("another rating", "1 1, 3 2, 4 2, 4.5 1, 5 2".into(), || bundles(&r.page(0..9)));
    u.say(vec![act(json!({"item": id_text(new_id(77)), "is": "rating", "set": {"title": "a rating by itself"}}))]).unwrap();
    until_is("a thing", vec!["a rating by itself".to_string()], || r.page(0..9).rows.into_iter().map(|r| r.title).collect());
}

#[test]
fn places() {
    let d = Dir::new("places");
    d.write("my space/_space/id.json", "{}");
    d.write("my space/drawings/a.draw", "x");
    d.write("older/_idek/id.json", "{}");
    let u = Umodex::open(Setup { umodo: Some(d.0.join("umodo")), ..d.setup("pc") }, |_| {}).unwrap();
    assert!(u.wait(std::time::Duration::from_secs(60)));
    let at = |a: &str, from: &str| u.place(a, Path::new(&d.path(from))).map(|p| umodo_formats::address::path_text(&p));
    assert_eq!(at("space:/drawings/a.draw", "my space/drawings/deep"), Some(d.path("my space/drawings/a.draw")));
    assert_eq!(at("space:/a.draw", "older/drawings"), Some(d.path("older/a.draw")));
    assert_eq!(at("space:/drawings/a.draw", "other"), None);
    let base = umodo_formats::address::path_text(&d.0);
    assert_eq!(at("umodo:/apps", ""), Some(format!("{base}/umodo/apps")));
    assert_eq!(at("profile:/a", ""), Some(format!("{base}/a")));
    assert!(at("home:/x.txt", "").is_some_and(|p| p.ends_with("/x.txt")));
    assert_eq!(at("volume:0000-0000/x", ""), None);
    let number = u.files().with(|disks| disks[0].about.number.clone());
    if !number.is_empty() {
        assert_eq!(at(&format!("volume:{number}/x"), ""), Some(u.files().with(|disks| format!("{}/x", disks[0].about.root.trim_end_matches('/')))));
    }
}

/// A program that fails at what it does with the news doesn't stop Umodex: neither files nor items are lost to it later.
#[test]
fn a_mistake_in_the_program() {
    let d = Dir::new("mistake");
    let (a, b) = (d.open("a"), d.open("b"));
    let times = Arc::new(AtomicUsize::new(0));
    let t = times.clone();
    let l = a.live(Ask { find: "mistake-".into(), ..Default::default() }, move |_| {
        if t.fetch_add(1, Relaxed) < 2 {
            panic!("a mistake");
        }
    });
    for i in 0..3 {
        d.write(&format!("mistake-{i}"), "x");
        b.say(vec![act(json!({"item": id_text(new_id(i as i64 + 1)), "is": "note", "set": {"title": format!("mistake-{i}")}}))]).unwrap();
        until("the file and the item", || l.page(0..50).rows.len() == 2 * (i + 1));
    }
    assert!(times.load(Relaxed) > 2);
}
