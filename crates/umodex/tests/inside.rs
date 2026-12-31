//! What stands in files of other programs.

mod common;
use common::samples::*;
use common::{Dir, found, rename, rows, say, until, until_is};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::time::{Duration, SystemTime};
use umodex::Umodex;

/// Puts a file there with this content.
fn put(d: &Dir, p: &str, b: &[u8]) -> String {
    let path = d.write(p, "");
    fs::write(&path, b).unwrap();
    path
}

fn open(d: &Dir, inside: &[&str]) -> Umodex {
    let u = Umodex::open(umodex::Setup { inside: inside.iter().map(|s| s.to_string()).collect(), ..d.setup("pc") }, |_| {}).unwrap();
    assert!(u.wait(Duration::from_secs(60)));
    u.catch_up();
    u
}

const ALL: &[&str] = &["@audio | @image | @video | @note"];

fn song(title: &str, artist: &str, album: &str, year: &str) -> Vec<u8> {
    flac(&[("TITLE", title), ("ARTIST", artist), ("ALBUM", album), ("DATE", year), ("TRACKNUMBER", "3/10")], 200)
}

/// Each kind of file, read by itself.
#[test]
fn what_is_read() {
    let d = Dir::new("read");
    let tags = [("INAM", "Sinnerman"), ("IART", "Nina Simone"), ("IPRD", "Pastel Blues"), ("IGNR", "Jazz")];
    let files: Vec<(&str, Vec<u8>, Value)> = vec![
        (
            "a.wav",
            wav(&tags, 1500),
            json!({"is": "song", "set": {"title": "Sinnerman", "artist": "Nina Simone", "album": "Pastel Blues", "genre": "Jazz", "length": {"duration": "1.5s"}, "bitrate": 128, "sample-rate": 8000, "channels": 1}}),
        ),
        ("only sound.WAV", wav(&[], 61_000), json!({"set": {"length": {"duration": "1m1s"}, "bitrate": 128, "sample-rate": 8000, "channels": 1}})),
        (
            "a.flac",
            flac(
                &[
                    ("TITLE", "Sinnerman"),
                    ("ARTIST", "Nina Simone"),
                    ("ARTIST", "Al Schackman"),
                    ("ALBUMARTIST", "Nina"),
                    ("DATE", "1965-10-01"),
                    ("TRACKNUMBER", "9/9"),
                    ("DISCNUMBER", "1"),
                ],
                622,
            ),
            json!({"is": "song", "set": {"title": "Sinnerman", "artist": ["Nina Simone", "Al Schackman"], "album-artist": "Nina", "year": 1965, "track": 9, "disc": 1, "length": {"duration": "10m22s"}, "sample-rate": 44100, "channels": 2}}),
        ),
        (
            "a.mp3",
            mp3(&[("TIT2", "Você é linda"), ("TPE1", "Caetano Veloso"), ("TYER", "1983"), ("TRCK", "2")], 200),
            json!({"is": "song", "set": {"title": "Você é linda", "artist": "Caetano Veloso", "year": 1983, "track": 2, "length": {"duration": "5.212s"}, "bitrate": 128, "sample-rate": 44100, "channels": 2}}),
        ),
        (
            "talk.mp3",
            mp3(&[("TIT2", "Part 1"), ("TPE1", "Somebody"), ("TCON", "Audiobook")], 200),
            json!({"set": {"title": "Part 1", "artist": "Somebody", "genre": "Audiobook", "length": {"duration": "5.212s"}, "bitrate": 128, "sample-rate": 44100, "channels": 2}}),
        ),
        // The first frame takes 32 kbit/s, and all of them much more. 1,000 of them are 26.122 s.
        ("says it.mp3", mp3_varied(1000, true), json!({"set": {"length": {"duration": "26.122s"}, "bitrate": 127, "sample-rate": 44100, "channels": 2}})),
        ("counted.mp3", mp3_varied(1000, false), json!({"set": {"length": {"duration": "26.122s"}, "bitrate": 127, "sample-rate": 44100, "channels": 2}})),
        // Two of them, one after the other. The first one only knows of itself.
        (
            "two in one.mp3",
            [mp3_varied(1000, true), mp3_varied(9000, false)].concat(),
            json!({"set": {"length": {"duration": "4m21.25s"}, "bitrate": 129, "sample-rate": 44100, "channels": 2}}),
        ),
        ("a.png", png(640, 480), json!({"set": {"width": 640, "height": 480}})),
        ("a.bmp", bmp(300, -200), json!({"set": {"width": 300, "height": 200}})),
        (
            "a.jpg",
            jpg(4000, 3000, "NIKON CORPORATION", "NIKON D750", "2026:07:15 18:30:12", 1),
            json!({"set": {"width": 4000, "height": 3000, "taken": "2026-07-15T18:30:12", "camera": "NIKON D750"}}),
        ),
        ("upright.jpeg", jpg(4000, 3000, "Samsung", "A11", "0000:00:00 00:00:00", 6), json!({"set": {"width": 3000, "height": 4000, "camera": "Samsung A11"}})),
        (
            "a.mp4",
            mp4(1920, 1080, 83_500, 1_790_000_000, false, "At the lake"),
            json!({"set": {"width": 1920, "height": 1080, "length": {"duration": "1m23.5s"}, "title": "At the lake", "taken": "2026-09-21T14:13:20Z"}}),
        ),
        ("upright.mov", mp4(1920, 1080, 1000, -2_082_844_800, true, ""), json!({"set": {"width": 1080, "height": 1920, "length": {"duration": "1s"}}})),
        ("a.mkv", mkv(1280, 720, 5000.5, "Stream"), json!({"set": {"width": 1280, "height": 720, "length": {"duration": "5s"}, "title": "Stream"}})),
        ("a.avi", avi(320, 240, 250, 40_000), json!({"set": {"width": 320, "height": 240, "length": {"duration": "10s"}}})),
        (
            "a.md",
            NOTE.into(),
            json!({"set": {
                "time": "2026-12-26T21:37:19", "project": "UMOD", "abstract": "What it is: an index", "people": ["Nina", "Kurt"], "done": false,
                "titles": ["Umodo Apps", "Umodo Apps; Core Apps badge", "Umodo Apps; User Apps", "Umodo Apps; User Apps; Menu Editor", "Files"],
                "links-to": ["Nina Simone", "Editor"],
            }, "add": {"tag": ["research/ai/task", "umodex", "tag/below", "deep"]}}),
        ),
        (
            "links.md",
            "[[A note]] and [[Folder/Another one#Part|that one]], once more [[a note]], `[[no link]]`, [[#Part of this]]\n\n\
             [a](../Sound/the%20waves.wav \"74 s\") [b](<c d.md#e>) [web](https://a.b/c.md) [mail](mailto:a@b.c) ![x](still-01.png)\n\n\
             | [[In a table\\|table]] | ![[pic (1).png|300]] |\n\n```\n[[code]]\n```\n".into(),
            json!({"set": {"links-to": ["A note", "Folder/Another one", "../Sound/the waves.wav", "c d.md", "still-01.png", "In a table", "pic (1).png"]}}),
        ),
        ("empty.md", vec![], json!({})),
        ("half.mp4", b"\0\0\0\x10ftypisom\0\0\0\0".to_vec(), json!({})),
    ];
    for (name, content, want) in &files {
        let p = put(&d, name, content);
        let got = serde_json::to_value(umodex::inside::read(&p).unwrap_or_else(|e| panic!("{name}: {e}"))).unwrap();
        let got: serde_json::Map<String, Value> =
            got.as_object().unwrap().iter().filter(|x| !["time", "by"].contains(&x.0.as_str())).map(|(k, v)| (k.clone(), v.clone())).collect();
        assert_eq!(Value::Object(got), *want, "{name}");
        // Half of it, or with something wrong in it, mustn't do any harm.
        let mut rng = fastrand::Rng::with_seed(name.len() as u64);
        for _ in 0..60 {
            let mut b = content.clone();
            if rng.bool() {
                b.truncate(rng.usize(..=b.len()));
            }
            for _ in 0..rng.usize(..8) {
                if let Some(x) = (!b.is_empty()).then(|| rng.usize(..b.len())) {
                    b[x] = rng.u8(..);
                }
            }
            fs::write(&p, &b).unwrap();
            let _ = umodex::inside::read(&p);
        }
    }
    for (name, content) in [("a.dsf", &b"\x1f\x8b not sound"[..]), ("b.mp3", b"no"), ("b.png", b"no"), ("a.txt", b"no")] {
        assert!(umodex::inside::read(&put(&d, name, content)).is_err(), "{name}");
    }
}

#[test]
fn found_by_it() {
    let d = Dir::new("inside");
    put(&d, "Music/03.flac", &song("Sinnerman", "Nina Simone", "Pastel Blues", "1965"));
    put(&d, "Music/04.flac", &song("Mood Indigo", "Nina Simone", "Little Girl Blue", "1959"));
    put(&d, "Music/05.mp3", &mp3(&[("TIT2", "Lithium"), ("TPE1", "Nirvana"), ("TYER", "1991")], 100));
    put(&d, "Photos/lake.jpg", &jpg(4000, 3000, "Canon", "Canon EOS R5", "2026:07:15 18:30:12", 8));
    put(&d, "Photos/icon.png", &png(32, 32));
    put(&d, "Notes/Planning.md", NOTE.as_bytes());
    put(&d, "Other/06.flac", &song("Feeling Good", "Nina Simone", "", "1965"));
    let u = open(&d, &["@audio in:Music", "@photo | @note"]);
    assert_eq!(u.to_read(), 0);
    for (text, want) in [
        ("artist:nina", vec!["03.flac", "04.flac"]),
        ("@song artist:nina year:1965", vec!["03.flac"]),
        ("@song length:>1m", vec!["03.flac", "04.flac"]),
        ("@song !artist:nina", vec!["05.mp3"]),
        ("title:sinnerman", vec!["03.flac"]),
        ("width:>=3000 taken:2026-07 camera:canon", vec!["lake.jpg"]),
        ("@photo =(width = height)", vec!["icon.png"]),
        ("@note titles:\"Umodo Apps; Core Apps\"", vec!["Planning.md"]),
        ("@note titles:\"Core Apps; Umodo Apps\"", vec![]),
        ("#umodex project:umod", vec!["Planning.md"]),
        ("people:nina", vec!["Planning.md"]),
        ("@artist nina", vec!["Nina Simone"]),
        ("@album year:1965", vec!["Pastel Blues"]),
    ] {
        assert_eq!(found(&u, text), want, "{text}");
    }
    assert_eq!(rows(&u, "@song", "year desc; title").into_iter().map(|r| r.title).collect::<Vec<_>>(), ["Lithium", "Sinnerman", "Mood Indigo"]);
    let row = rows(&u, "title:sinnerman", "name").remove(0);
    assert_eq!((row.kind.as_str(), &row.infos["artist"], &row.infos["track"]), ("song", &json!("Nina Simone"), &json!(3)));
    // Long lists are only told if somebody asks for them.
    assert!(!rows(&u, "@note", "name")[0].infos.contains_key("titles"));
    let infos = u.row_of(&d.path("Notes/Planning.md")).unwrap().infos;
    assert_eq!((infos["titles"].as_array().unwrap().len(), &infos["links-to"]), (5, &json!(["Nina Simone", "Editor"])));
    assert_eq!(found(&u, "links-to:editor"), ["Planning.md"]);
    // Nobody has said anything, so nothing is written down.
    drop(u);
    assert_eq!(logged(&d), "");
}

/// All that stands in the logs.
fn logged(d: &Dir) -> String {
    let mut out = String::new();
    for f in fs::read_dir(d.0.join("logs/pc")).into_iter().flatten().flatten() {
        out += &fs::read_to_string(f.path()).unwrap();
    }
    out
}

/// What somebody says counts more than what stands in a file, and a note counts from when it was last written.
#[test]
fn what_counts() {
    let d = Dir::new("counts");
    let p = put(&d, "a.flac", &song("Sinnerman", "Nina Simone", "Pastel Blues", "1965"));
    put(&d, "b.flac", &song("Be My Husband", "Nina", "", "1965"));
    d.write("b.flac.jinfo", r#"{"umodo":"jinfo/1","item":"recording","infos":{"artist":"Nina Simone"},"tags":["live"]}"#);
    let n = d.write("n.md", "---\nrating: 3\nstatus: open\ntags: [a, b]\n---\n# One\n");
    let u = open(&d, ALL);
    until_is("the jinfo counts more", vec!["b.flac".to_string()], || found(&u, "artist:\"Nina Simone\" #live title:husband @recording"));
    // From here on it is an item that lasts, and still has what stands in its file.
    say(&u, &p, json!({"set": {"title": "Sinner Man", "rating": 5}, "add": {"tag": "good"}}));
    assert_eq!(found(&u, "rating:5 artist:nina year:1965 @song #good"), ["a.flac"]);
    assert_eq!((rows(&u, "a.flac", "name")[0].title.as_str(), found(&u, "title:sinnerman").len()), ("Sinner Man", 0));
    say(&u, &p, json!({"drop": {"title": true, "year": true}, "add": {"artist": "Al Schackman"}}));
    assert_eq!((found(&u, "a.flac title:sinner").len(), found(&u, "a.flac year:*").len()), (0, 0));
    assert_eq!(rows(&u, "a.flac", "name")[0].infos["artist"], json!(["Nina Simone", "Al Schackman"]));
    // Said later than the note was written.
    std::thread::sleep(Duration::from_millis(1100));
    say(&u, &n, json!({"set": {"rating": 5}, "add": {"tag": "c"}, "drop": {"tag": "a"}}));
    assert_eq!(rows(&u, "n.md", "name")[0].infos["tag"], json!(["b", "c"]));
    assert_eq!(found(&u, "n.md rating:5 status:open #c !#a"), ["n.md"]);
    // Written later than it was said.
    std::thread::sleep(Duration::from_millis(1100));
    fs::write(&n, "---\nrating: 4\ntags: [a, d]\n---\n# Two\n").unwrap();
    until_is("what the note says now", vec!["n.md".to_string()], || found(&u, "n.md rating:4 #a #c #d !#b titles:two !status:*"));
    // Whoever takes back that it is an item leaves it as a file that says something.
    let id = u.about(&p).unwrap().item;
    u.say(vec![common::act(json!({"item": id, "gone": true}))]).unwrap();
    until_is("only what the file says", (1, 0), || (found(&u, "title:sinnerman year:1965").len(), found(&u, "rating:5 | #good").len()));
    // The logs say the same after a restart.
    let all = |u: &Umodex| rows(u, "@file", "name").into_iter().map(|r| (r.title, r.kind, Value::Object(r.infos))).collect::<Vec<_>>();
    let was = all(&u);
    drop(u);
    let u = open(&d, ALL);
    until_is("the same as before", was, || all(&u));
}

/// Files go elsewhere, are written anew and deleted.
#[test]
fn follows_files() {
    let d = Dir::new("follows");
    for i in 0..20 {
        put(&d, &format!("Music/{i:02}.flac"), &song(&format!("Song {i}"), if i % 2 == 0 { "Even" } else { "Odd" }, "Album", "2001"));
    }
    let u = open(&d, &["@audio in:Music", "@note"]);
    let lines = || fs::read_to_string(d.0.join("index-pc/inside.jsonl")).unwrap().lines().count();
    assert_eq!((found(&u, "artist:even").len(), lines()), (10, 21));
    // That somebody reads a file is no news of it.
    std::thread::sleep(Duration::from_millis(700));
    assert_eq!(lines(), 21);
    rename(d.path("Music/00.flac"), d.path("Music/zero.flac")).unwrap();
    until_is("another name", vec!["zero.flac".to_string()], || found(&u, "title:\"song 0\""));
    fs::create_dir_all(d.path("Music/Old")).unwrap();
    rename(d.path("Music/02.flac"), d.path("Music/Old/02.flac")).unwrap();
    until_is("another folder", d.path("Music/Old/02.flac"), || {
        rows(&u, "title:\"song 2\"", "name").pop().and_then(|r| r.file).map_or(String::new(), |f| f.path)
    });
    rename(d.path("Music/Old"), d.path("Music/New")).unwrap();
    until_is("the folder has another name", d.path("Music/New/02.flac"), || {
        rows(&u, "title:\"song 2\"", "name").pop().and_then(|r| r.file).map_or(String::new(), |f| f.path)
    });
    // Where nobody looks into files.
    rename(d.path("Music/New"), d.path("Elsewhere")).unwrap();
    until("out of sight", || found(&u, "title:\"song 2\"").is_empty());
    rename(d.path("Elsewhere"), d.path("Music/Back")).unwrap();
    until("back again", || found(&u, "title:\"song 2\"") == ["02.flac"]);
    fs::remove_file(d.path("Music/04.flac")).unwrap();
    until("deleted", || found(&u, "title:\"song 4\"").is_empty());
    // Programs write beside the old file and put the new one in its place.
    let new = put(&d, "Music/tmp", &song("Song 6b", "Even", "Album", "2002"));
    rename(new, d.path("Music/06.flac")).unwrap();
    until("replaced", || found(&u, "title:\"song 6b\" year:2002") == ["06.flac"]);
    put(&d, "Music/08.flac", b"broken");
    until("broken", || found(&u, "title:\"song 8\"").is_empty() && u.to_read() == 0);
    put(&d, "Music/08.flac", &song("Song 8b", "Even", "Album", "2003"));
    until("and whole again", || found(&u, "title:\"song 8b\"") == ["08.flac"]);
    // A copy that comes with its folder.
    fs::create_dir_all(d.path("Copy/a")).unwrap();
    fs::copy(d.path("Music/10.flac"), d.path("Copy/a/10b.flac")).unwrap();
    rename(d.path("Copy"), d.path("Music/Copy")).unwrap();
    until("a copy", || found(&u, "title:\"song 10\"") == ["10.flac", "10b.flac"]);
    until_is("all", (10, 9), || (found(&u, "artist:even").len(), found(&u, "artist:even in:Music !in:Copy").len()));
    let n = d.write("n.md", "# One\n");
    until("a new note", || found(&u, "titles:one") == ["n.md"]);
    // Twice within one second.
    fs::write(&n, "# Two\n").unwrap();
    until("heading two", || found(&u, "titles:two") == ["n.md"] && found(&u, "titles:one").is_empty());
    fs::write(&n, "# Six\n").unwrap();
    until("heading six", || found(&u, "titles:six") == ["n.md"] && found(&u, "titles:two").is_empty());
    let all = |u: &Umodex| rows(u, "@file", "path").into_iter().map(|r| (r.file.unwrap().path, r.title, Value::Object(r.infos))).collect::<Vec<_>>();
    until("nothing left to read", || u.to_read() == 0);
    let was = all(&u);
    drop(u);
    // Nobody has spoken of any of them.
    assert_eq!(logged(&d), "");
    let read = fs::read_to_string(d.0.join("index-pc/inside.jsonl")).unwrap();
    let u = open(&d, &["@audio in:Music", "@note"]);
    let names = |l: &[(String, String, Value)]| l.iter().map(|x| x.0.rsplit('/').next().unwrap().to_string()).collect::<Vec<_>>();
    assert_eq!(names(&all(&u)), names(&was));
    for (a, b) in all(&u).iter().zip(&was) {
        assert_eq!(a, b);
    }
    assert_eq!(all(&u).len(), was.len());
    let now = fs::read_to_string(d.0.join("index-pc/inside.jsonl")).unwrap();
    let again: Vec<&str> = now.strip_prefix(&read).unwrap().lines().collect();
    // The note can have been read while it was being written: its time changes once more when it is closed.
    assert!(again.iter().all(|l| l.contains("/n.md\"")), "these had to be read again: {again:#?}");
}

/// Whatever is done with files: in the end each has what stands in it, and what was said about it.
#[test]
fn whatever_happens() {
    let n = std::env::var("SEEDS").ok().and_then(|s| s.parse().ok()).unwrap_or(4);
    let first = std::env::var("SEED").ok().and_then(|s| s.parse().ok()).unwrap_or(0);
    let threads: Vec<_> = (first..first + n).map(|seed| std::thread::spawn(move || random(seed))).collect();
    for (t, seed) in threads.into_iter().zip(first..) {
        t.join().unwrap_or_else(|_| panic!("seed {seed}"));
    }
}

/// What a test did, told if it fails, or if `SHOW` is set.
struct Did(std::cell::RefCell<Vec<(std::time::Instant, String)>>);

impl Did {
    fn add(&self, s: String) {
        self.0.borrow_mut().push((std::time::Instant::now(), s));
    }
}

impl Drop for Did {
    fn drop(&mut self) {
        if std::thread::panicking() || std::env::var_os("SHOW").is_some() {
            let l = self.0.borrow();
            let one = |x: &(std::time::Instant, String)| format!("{:>6} {}\n", (x.0 - l[0].0).as_millis(), x.1);
            eprintln!("{}", l.iter().map(one).collect::<String>());
        }
    }
}

fn random(seed: u64) {
    let d = Dir::new(&format!("random-{seed}"));
    let mut rng = fastrand::Rng::with_seed(seed);
    // The files that are there, with the rating that was said.
    let mut files: BTreeMap<String, Option<u8>> = BTreeMap::new();
    let mut folders: Vec<String> = ["", "A/", "B/", "A/C/", "Not/"].map(str::to_string).to_vec();
    for f in &folders {
        fs::create_dir_all(d.path(f)).unwrap();
    }
    let look = &["<@audio | @image | @note> !in:Not"];
    let mut u = Some(open(&d, look));
    let numbered = seekore::sys::number_of(&d.path("")).is_some();
    // Is there more to tell a file by than its number, which the next new one gets once it is deleted? On Android there often
    // isn't. Then only its size and time can tell, and a file that was both moved and changed can't be known again.
    let told_apart = seekore::sys::number_of(&d.path("")).is_some_and(|n| n.turn().is_some()) || fs::metadata(d.path("")).unwrap().created().is_ok();
    let mut left: BTreeSet<String> = Default::default();
    // These were moved or saved while nobody was there to see it. After both, nobody could know them again.
    let (mut away, mut saved): (BTreeSet<String>, BTreeSet<String>) = Default::default();
    // The same if both happen before the index has heard of the first.
    let marks = std::cell::Cell::new(0);
    let settle = |u: &Option<Umodex>, saved: &mut BTreeSet<String>, p: &str| match u {
        Some(u) => {
            marks.set(marks.get() + 1);
            let mark = d.write(&format!("Not/mark-{}", marks.get()), "");
            // The items hear of it when the index is through with all that was reported.
            until("the index has heard of it", || u.row_of(&mark).is_some() && !u.files().with(|d| u.state().is_late(d)));
            fs::remove_file(mark).unwrap();
        }
        None => drop(saved.insert(p.to_string())),
    };
    let made = std::cell::Cell::new(0);
    let content = |rng: &mut fastrand::Rng, ext: &str| -> Vec<u8> {
        let word = ["one", "two", "six", "eleven", "Sinnerman"][rng.usize(..5)];
        made.set(made.get() + usize::from(!told_apart));
        let mut c = match ext {
            "flac" => song(word, ["Nina", "Bob"][rng.usize(..2)], ["", "Album"][rng.usize(..2)], "1965"),
            "wav" => return wav(&[("INAM", word), ("IART", "Nina")][..rng.usize(..3)], 100 + made.get() as u32),
            "png" => png(rng.u32(1..4), 7),
            _ if rng.u8(..4) == 0 => b"nothing\n".to_vec(),
            _ => format!("---\nstatus: {word}\n---\n# {word}\n#{word} #more\n").into(),
        };
        c.extend(vec![b'\n'; made.get()]);
        c
    };
    let did = Did(Default::default());
    const EXT: [&str; 4] = ["flac", "wav", "png", "md"];
    let id = |u: &Umodex, p: &str| u.about(p).unwrap().item;
    for _ in 0..rng.usize(20..80) {
        let some: Option<(String, Option<u8>)> = (!files.is_empty()).then(|| files.iter().nth(rng.usize(..files.len())).map(|x| (x.0.clone(), *x.1)).unwrap());
        let ext = EXT[rng.usize(..4)];
        let free = |rng: &mut fastrand::Rng, ext: &str| format!("{}{}.{ext}", folders[rng.usize(..folders.len())], ["a", "b", "c", "d"][rng.usize(..4)]);
        // Somebody who gives a file another name and puts something else in its place at once saves it.
        let taken = |files: &BTreeMap<String, Option<u8>>, left: &BTreeSet<String>, p: &str| files.contains_key(p) || left.contains(p);
        let pause = |rng: &mut fastrand::Rng| std::thread::sleep(Duration::from_millis([0, 0, 1, 5, 20, 60][rng.usize(..6)]));
        let can_move = numbered || u.is_some();
        match (rng.u8(..15), some) {
            (0..=2, _) => {
                // New, or something else in it from now on.
                let p = free(&mut rng, ext);
                if !left.contains(&p) && (told_apart || !away.contains(&p)) {
                    saved.extend((u.is_none() && !told_apart).then(|| p.clone()));
                    did.add(format!("write {p}"));
                    put(&d, &p, &content(&mut rng, ext));
                    files.entry(p).or_default();
                }
            }
            (3, Some((p, _))) if !away.contains(&p) => {
                settle(&u, &mut saved, &p);
                put(&d, "Not/tmp", &content(&mut rng, p.rsplit_once('.').unwrap().1));
                did.add(format!("replace {p}"));
                rename(d.path("Not/tmp"), d.path(&p)).unwrap();
                settle(&u, &mut saved, &p);
            }
            (4 | 5, Some((p, r))) if can_move && !saved.contains(&p) => {
                let to = free(&mut rng, p.rsplit_once('.').unwrap().1);
                if !taken(&files, &left, &to) {
                    did.add(format!("rename {p} {to}"));
                    rename(d.path(&p), d.path(&to)).unwrap();
                    files.remove(&p);
                    away.extend(u.is_none().then(|| to.clone()));
                    files.insert(to, r);
                    left.extend(r.map(|_| p));
                }
            }
            (6, Some((p, _))) => {
                let to = free(&mut rng, p.rsplit_once('.').unwrap().1);
                if !taken(&files, &left, &to) {
                    did.add(format!("copy {p} {to}"));
                    fs::copy(d.path(&p), d.path(&to)).unwrap();
                    files.insert(to, None);
                }
            }
            (7, Some((p, r))) => {
                if let Some(u) = u.as_ref().filter(|_| r.is_some()) {
                    // Otherwise the item looks for its file, and would take another one like it.
                    u.say(vec![common::act(json!({"item": id(u, &d.path(&p)), "gone": true}))]).unwrap();
                }
                if r.is_none() || u.is_some() {
                    did.add(format!("delete {p} {r:?}"));
                    fs::remove_file(d.path(&p)).unwrap();
                    files.remove(&p);
                }
            }
            (8 | 9, Some((p, _))) => {
                if let Some(u) = &u {
                    let r = rng.u8(1..6);
                    did.add(format!("rate {p} {r}"));
                    say(u, &d.path(&p), json!({"set": {"rating": r}}));
                    files.insert(p, Some(r));
                }
            }
            (10, _) if can_move => {
                // A folder goes elsewhere, with all that is in it.
                let from = folders[rng.usize(1..4)].clone();
                let to = format!("{}{}/", ["", "B/", "Not/"][rng.usize(..3)], ["E", "F", "G"][rng.usize(..3)]);
                let up = &to[..to[..to.len() - 1].rfind('/').map_or(0, |i| i + 1)];
                let new = |p: &String| p.strip_prefix(&from).map_or(p.clone(), |r| format!("{to}{r}"));
                let there = |f: &str| fs::exists(d.path(f)).unwrap();
                if !to.starts_with(&from)
                    && !there(&to)
                    && there(&from)
                    && folders.iter().any(|f| f == up)
                    && !files.keys().any(|p| left.contains(&new(p)))
                    && !saved.iter().any(|p| p.starts_with(&from))
                {
                    did.add(format!("move {from} {to}"));
                    rename(d.path(&from), d.path(&to)).unwrap();
                    folders = folders.iter().map(new).collect();
                    // Items are still written down where they were before Umodex was closed: so the old places count, too.
                    left = left
                        .iter()
                        .map(new)
                        .chain(left.iter().cloned())
                        .chain(files.iter().filter(|(p, r)| r.is_some() && p.starts_with(&from)).map(|x| x.0.clone()))
                        .collect();
                    files = files.iter().map(|(p, r)| (new(p), *r)).collect();
                    away = away.iter().map(new).chain(files.keys().filter(|p| u.is_none() && p.starts_with(&to)).cloned()).collect();
                }
            }
            (12, Some((p, _))) if !away.contains(&p) && !left.contains(&format!("{p}~")) => {
                settle(&u, &mut saved, &p);
                // As many programs save: the old one stays there under another name, or is deleted then.
                let old = format!("{p}~");
                let stays = rng.bool();
                did.add(format!("save {p} with a copy that stays: {stays}"));
                rename(d.path(&p), d.path(&old)).unwrap();
                // The one that had this name before is replaced as well.
                saved.extend((u.is_none() && files.contains_key(&old)).then(|| old.clone()));
                pause(&mut rng);
                put(&d, &p, &content(&mut rng, p.rsplit_once('.').unwrap().1));
                pause(&mut rng);
                if stays || files.get(&old).is_some_and(|r| r.is_some()) {
                    files.entry(old).or_default();
                } else {
                    fs::remove_file(d.path(&old)).unwrap();
                    files.remove(&old);
                }
                settle(&u, &mut saved, &p);
            }
            (13, Some((p, _))) if !away.contains(&p) => {
                settle(&u, &mut saved, &p);
                // As Word saves.
                did.add(format!("save {p} in three steps"));
                let up = &p[..p.rfind('/').map_or(0, |i| i + 1)];
                let (new, old) = (format!("{up}~new.tmp"), format!("{up}~old.tmp"));
                put(&d, &new, &content(&mut rng, p.rsplit_once('.').unwrap().1));
                pause(&mut rng);
                rename(d.path(&p), d.path(&old)).unwrap();
                pause(&mut rng);
                rename(d.path(&new), d.path(&p)).unwrap();
                pause(&mut rng);
                fs::remove_file(d.path(&old)).unwrap();
                settle(&u, &mut saved, &p);
            }
            (14, Some((p, Some(r)))) if can_move && !saved.contains(&p) => {
                // Two of them change places.
                let other = files
                    .iter()
                    .find(|(o, s)| **o != p && !saved.contains(*o) && s.is_some() && o.rsplit_once('.').unwrap().1 == p.rsplit_once('.').unwrap().1);
                if let Some((o, s)) = other.map(|x| (x.0.clone(), *x.1)) {
                    did.add(format!("swap {p} {o}"));
                    for (from, to) in [(&p, &"between".to_string()), (&o, &p), (&"between".to_string(), &o)] {
                        rename(d.path(from), d.path(to)).unwrap();
                        pause(&mut rng);
                    }
                    away.extend(u.is_none().then(|| [p.clone(), o.clone()]).into_iter().flatten());
                    files.extend([(p, s), (o, Some(r))]);
                }
            }
            (11, _) => match rng.u8(..3) {
                0 if u.is_some() => {
                    settle(&u, &mut saved, "");
                    u = None;
                    left.clear();
                    // Without what was known of the disk, only the numbers of the files can tell.
                    let gone = rng.u8(..3) == 0;
                    if gone {
                        fs::remove_dir_all(d.0.join("index-pc")).unwrap();
                    }
                    did.add(format!("closed{}", if gone { ", and the index is gone" } else { "" }));
                }
                _ if u.is_none() => {
                    did.add("open".into());
                    u = Some(open(&d, look));
                    saved.clear();
                    away.clear();
                }
                _ => {
                    let ms = rng.u64(..400);
                    did.add(format!("wait {ms}"));
                    std::thread::sleep(Duration::from_millis(ms));
                }
            },
            _ => {}
        }
    }
    let want: Vec<(String, Value)> = files
        .iter()
        .map(|(p, r)| {
            let mut infos = serde_json::Map::new();
            if !p.starts_with("Not/") {
                let a = umodex::inside::read(&d.path(p)).unwrap_or_default();
                infos.extend(a.set.0.into_iter().chain(a.add.0));
            }
            infos.extend(r.map(|r| ("rating".to_string(), json!(r))));
            (p.clone(), Value::Object(infos))
        })
        .collect();
    let is = |u: &Umodex| {
        let one = |p: &String| {
            // One tag stands there by itself.
            let one = |(k, v): (String, Value)| (k.clone(), if k == "tag" && !v.is_array() { json!([v]) } else { v });
            u.row_of(&d.path(p)).map_or(json!("not there"), |r| Value::Object(r.infos.into_iter().map(one).collect()))
        };
        files.keys().map(|p| (p.clone(), one(p))).collect::<Vec<_>>()
    };
    let u = u.unwrap_or_else(|| open(&d, look));
    // Only what is wrong.
    let wrong = |u: &Umodex| is(u).into_iter().zip(&want).filter(|(a, b)| a != *b).map(|(a, b)| (a.0, a.1, b.1.clone())).collect::<Vec<_>>();
    let paths: BTreeSet<String> = files.keys().map(|p| d.path(p)).collect();
    let there = |u: &Umodex| rows(u, "@file", "path").into_iter().map(|r| r.file.unwrap().path).collect::<BTreeSet<_>>();
    if std::env::var("SEED").is_ok() {
        std::thread::sleep(Duration::from_millis(2500));
        if !wrong(&u).is_empty() {
            did.add(logged(&d).replace(&d.path(""), ""));
            for r in rows(&u, "rating:*", "name") {
                did.add(format!("{:?} {:?} {} {:?}", r.path, r.file.map(|f| f.path), r.missing, r.infos.get("rating")));
            }
        }
    }
    let odd = |u: &Umodex| there(u).symmetric_difference(&paths).cloned().collect::<Vec<_>>();
    until_is(&format!("seed {seed}"), (vec![], vec![]), || (wrong(&u), odd(&u)));
    let all = |u: &Umodex| rows(u, "@file", "path").into_iter().map(|r| (r.file.unwrap().path, r.kind, r.title, Value::Object(r.infos))).collect::<Vec<_>>();
    let was = all(&u);
    drop(u);
    let u = open(&d, look);
    assert_eq!(wrong(&u), [], "seed {seed}, after a restart");
    assert_eq!(all(&u), was, "seed {seed}, after a restart");
    drop(u);
    fs::remove_dir_all(d.0.join("index-pc")).unwrap();
    let u = open(&d, look);
    assert_eq!(wrong(&u), [], "seed {seed}, all read again");
    assert_eq!(all(&u), was, "seed {seed}, all read again");
    // Only what somebody has spoken of is in the logs.
    let ids: BTreeSet<String> = logged(&d).lines().filter_map(|l| serde_json::from_str::<Value>(l).unwrap()["item"].as_str().map(str::to_string)).collect();
    assert!(ids.iter().all(|i| umodex::id(i).is_some_and(|i| i >> 76 & 15 != 8)), "seed {seed}: {ids:?}");
}

/// Items that are only there because of what stands in a file or beside it.
#[test]
fn nobody_spoke_of() {
    let d = Dir::new("made");
    let j = |r: u8| format!(r#"{{"umodo":"jinfo/1","infos":{{"rating":{r}}}}}"#);
    d.write("one/a.txt", "a");
    d.write("one/a.txt.jinfo", &j(1));
    d.write("one/sub/b.pdf", "b");
    d.write("one/sub/b.pdf.jinfo", &j(2));
    d.write("one/sub/plan.umenu", r#"{"umodo":"menu/1","title":"Work","tags":["office"],"items":[]}"#);
    let u = open(&d, ALL);
    let at = |text: &str| rows(&u, text, "path").into_iter().filter_map(|r| r.file).map(|f| f.path).collect::<Vec<_>>();
    until_is("read", (vec![d.path("one/a.txt")], vec![d.path("one/sub/b.pdf")], 1), || (at("rating:1"), at("rating:2"), at("#office").len()));
    // The file goes elsewhere, and what stood beside it doesn't count there; then that comes along.
    fs::create_dir(d.path("two")).unwrap();
    rename(d.path("one/a.txt"), d.path("two/a.txt")).unwrap();
    until("without", || at("rating:1").is_empty() && at("a.txt !ext:jinfo") == [d.path("two/a.txt")]);
    rename(d.path("one/a.txt.jinfo"), d.path("two/a.txt.jinfo")).unwrap();
    until_is("and with it", vec![d.path("two/a.txt")], || at("rating:1"));
    // A folder with all that is in it, twice.
    for to in ["two/sub", "three"] {
        let from = if to == "three" { "two/sub" } else { "one/sub" };
        rename(d.path(from), d.path(to)).unwrap();
        until_is(to, (vec![d.path(&format!("{to}/b.pdf"))], vec![d.path(&format!("{to}/plan.umenu"))]), || (at("rating:2"), at("#office")));
    }
    d.write("three/b.pdf.jinfo", &j(3));
    until_is("changed at its new place", (vec![d.path("three/b.pdf")], vec![]), || (at("rating:3"), at("rating:2")));
    assert_eq!(logged(&d), "");
    // A page of the file is another thing.
    let page = umodex::serve::read_act(&u, &json!({"file": d.path("three/b.pdf"), "part": "page=3", "is": "place", "set": {"colour": "red"}})).unwrap();
    u.say(vec![page]).unwrap();
    until_is("the page", 1, || rows(&u, "@place", "name").len());
    assert_eq!(rows(&u, "@place", "name")[0].infos, json!({"colour": "red"}).as_object().unwrap().clone());
    assert_eq!(at("rating:3"), [d.path("three/b.pdf")]);
    // Where capitals make another file of it.
    put(&d, "a.flac", &song("Small", "Nina", "", ""));
    if fs::metadata(d.path("A.flac")).is_err() {
        put(&d, "A.flac", &song("Large", "Nina", "", ""));
        until_is("both", vec![("A.flac".to_string(), "Large".to_string()), ("a.flac".to_string(), "Small".to_string())], || {
            let mut l: Vec<(String, String)> = rows(&u, "artist:nina", "name").into_iter().map(|r| (r.file.unwrap().name, r.title)).collect();
            l.sort();
            l
        });
    }
}

/// What was read is kept, and only read again if the file is another one.
#[test]
fn is_kept() {
    let d = Dir::new("kept");
    put(&d, "a.flac", &song("Sinnerman", "Nina Simone", "", "1965"));
    put(&d, "b.png", &png(5, 6));
    d.write("silent.md", "nothing\n");
    drop(open(&d, ALL));
    let kept = d.0.join("index-pc/inside.jsonl");
    let text = fs::read_to_string(&kept).unwrap();
    assert_eq!(text.lines().count(), 4, "{text}");
    // It believes what stands there.
    fs::write(&kept, text.replace("Nina Simone", "Somebody Else")).unwrap();
    let u = open(&d, ALL);
    assert_eq!(found(&u, "artist:else"), ["a.flac"]);
    assert_eq!(fs::read_to_string(&kept).unwrap().lines().count(), 4);
    drop(u);
    // But not about a file that was changed since, nor what another version has read.
    std::thread::sleep(Duration::from_millis(1100));
    put(&d, "a.flac", &song("Sinnerman", "Nina Simone!", "", "1965"));
    let u = open(&d, ALL);
    until("read again", || found(&u, "artist:nina") == ["a.flac"] && found(&u, "artist:else").is_empty());
    drop(u);
    let text = fs::read_to_string(&kept).unwrap();
    fs::write(&kept, text.replacen("\"inside\":", "\"inside\":9", 1).replace("Nina", "Ann")).unwrap();
    let u = open(&d, ALL);
    assert_eq!((found(&u, "artist:nina").len(), found(&u, "artist:ann").len(), found(&u, "width:5").len()), (1, 0, 1));
    drop(u);
    // Nor about one that was changed once more in the same second, after Umodex had ended. That second is still to come, however
    // slow this device is.
    let second = SystemTime::UNIX_EPOCH + Duration::from_secs(SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).unwrap().as_secs() + 600);
    let write = |width: u32, ms: u64| {
        let p = put(&d, "c.png", &png(width, 7));
        fs::File::options().write(true).open(&p).unwrap().set_modified(second + Duration::from_millis(ms)).unwrap();
        fs::metadata(&p).unwrap().modified().unwrap()
    };
    let was = write(1, 200);
    assert_eq!(found(&open(&d, ALL), "width:1"), ["c.png"]);
    if write(2, 600) != was {
        let u = open(&d, ALL);
        assert_eq!((found(&u, "width:2"), found(&u, "width:1").len()), (vec!["c.png".to_string()], 0));
    }
}
