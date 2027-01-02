//! Searches in the index against the plainest way to search: going through a list of files, one by one.

use seekore::build::{Batch, Numbers, build};
use seekore::disk::{About, Disk, Meta, NONE, attr};
use seekore::find::OnlyFiles;
use seekore::found::{Sort, search};
use seekore::live::Changed;
use seekore::plan::{Key, Plan};
use std::collections::{HashMap, HashSet};
use umodo_formats::fold::fold;
use umodo_formats::formula;
use umodo_formats::query::{Fit, Matcher, Pattern, Piece, Query, Relation, Test, TextMatcher, parse, words};
use umodo_formats::time::{Now, SECOND, Time, utc_text};
use umodo_formats::value::Value;

struct File {
    /// Without a `/` at the end.
    path: String,
    size: u64,
    meta: Meta,
    kids: usize,
}

impl File {
    fn name(&self) -> &str {
        self.path.rsplit('/').next().unwrap()
    }
    fn up(&self) -> Option<&str> {
        self.path.rsplit_once('/').map(|x| x.0)
    }
    fn folder(&self) -> bool {
        self.meta.attr & 1 == 1
    }
    fn ext(&self) -> Option<&str> {
        self.name().rsplit_once('.').filter(|x| !self.folder() && !x.0.is_empty()).map(|x| x.1)
    }
}

struct Plain<'a> {
    all: &'a [File],
    by: HashMap<&'a str, usize>,
    now: Now,
}

impl Plain<'_> {
    fn value(&self, k: Key, f: &File) -> Option<Value> {
        let time = |t: u32| (t != 0).then(|| utc_text(t as i64 * SECOND)).map(|s| Value::Time(Time::read(&s).unwrap(), s));
        Some(match k {
            Key::Name => Value::Text(f.name().into()),
            Key::Stem => Value::Text(f.ext().map_or(f.name(), |e| &f.name()[..f.name().len() - e.len() - 1]).into()),
            Key::Ext => Value::Text(f.ext()?.into()),
            Key::Path => Value::Text(if f.path.len() < 3 && !f.path.contains('/') { format!("{}/", f.path) } else { f.path.clone() }),
            Key::ParentName => Value::Text(f.up()?.rsplit('/').next().unwrap().into()),
            Key::Size => Value::Number(f.size as f64),
            Key::Modified => time(f.meta.time)?,
            Key::Created => time(f.meta.made)?,
            Key::Depth => Value::Number(f.path.matches('/').count() as f64),
            Key::Length => Value::Number(f.name().chars().count() as f64),
            Key::Children => Value::Number(f.folder().then_some(f.kids as f64)?),
        })
    }

    /// Paths by an expression that is written here once more, in its own way.
    fn path(&self, p: &Pattern, path: &str, folder: bool) -> bool {
        assert_eq!(p.exact, Default::default());
        let text: String = p
            .pieces
            .iter()
            .map(|x| match x {
                Piece::Text(s) => regex::escape(&fold(&s.replace('\\', "/"))),
                Piece::Some => "[^/]*".into(),
                Piece::Any => ".*".into(),
                Piece::One => "[^/]".into(),
            })
            .collect();
        let text = text.replace("/.*/", "/(.*/)?");
        let text = text.strip_prefix(".*/").map_or(text.clone(), |t| format!("(.*/)?{t}"));
        let path = fold(path);
        if !p.has_wildcards() && p.fit == Fit::In && !folder {
            return regex::Regex::new(&text).unwrap().is_match(&path);
        }
        let text = if folder {
            text.trim_end_matches('/')
        } else if p.fit == Fit::In {
            text.trim_start_matches('/')
        } else {
            &text
        };
        let rooted = text.starts_with('/') || text.get(1..2) == Some(":") || text.is_empty() || p.fit == Fit::Whole;
        regex::Regex::new(&format!("^{}{text}$", if rooted { "" } else { "(.*/)?" })).unwrap().is_match(&path)
    }

    fn up<'a>(&'a self, f: &File) -> Option<&'a File> {
        self.by.get(f.up()?).map(|i| &self.all[*i])
    }

    fn near(&self, r: Relation, f: &File, of: &Query) -> bool {
        let fits = |g: &File| self.fits(of, g);
        let below = |g: &File, f: &File| g.path.strip_prefix(&f.path).is_some_and(|r| r.starts_with('/'));
        match r {
            Relation::Parent => self.up(f).is_some_and(fits),
            Relation::Child => self.all.iter().any(|g| g.up() == Some(&f.path) && fits(g)),
            Relation::Sibling => self.all.iter().any(|g| g.path != f.path && g.up().is_some() && g.up() == f.up() && self.up(f).is_some() && fits(g)),
            Relation::Relative => [Relation::Parent, Relation::Child, Relation::Sibling].iter().any(|r| self.near(*r, f, of)),
            Relation::Ancestor => self.all.iter().any(|g| below(f, g) && fits(g)),
            Relation::Descendant => self.all.iter().any(|g| below(g, f) && fits(g)),
        }
    }

    fn fits(&self, q: &Query, f: &File) -> bool {
        match q {
            Query::Any => true,
            Query::All(l) => l.iter().all(|q| self.fits(q, f)),
            Query::One(l) => l.iter().any(|q| self.fits(q, f)),
            Query::Not(q) => !self.fits(q, f),
            Query::Text(p) if p.is_path() => self.path(p, &f.path, false),
            Query::Text(p) => TextMatcher::new(p).matches(f.name()),
            Query::Kind(l) => l.iter().any(|k| match words::is_disk(k) {
                Some("file") => !f.folder(),
                Some("folder") => f.folder(),
                Some(_) => true,
                None => words::file_kind(k).is_some_and(|k| f.ext().is_some_and(|e| k.ext.contains(&fold(e).as_str()))),
            }),
            Query::Near { relation, of } => self.near(*relation, f, of),
            Query::Formula(t) => formula::parse(t).is_ok_and(|x| {
                x.run(&|p: &umodo_formats::infos::InfoPath| Key::read(&p.branch()).and_then(|k| self.value(k, f)).into_iter().collect::<Vec<_>>(), &self.now)
                    .is_true()
            }),
            Query::Key { key, tests } => tests.iter().any(|t| {
                let word = if let Test::Like(p) = t { p.plain().unwrap_or("?") } else { "" };
                match words::file_key(key).unwrap().name {
                    "in" => {
                        let Test::Like(p) = t else { return false };
                        let mut at = f.up();
                        while let Some(x) = at {
                            if self.path(p, x, true) {
                                return true;
                            }
                            at = x.rsplit_once('/').map(|x| x.0);
                        }
                        false
                    }
                    "is" => match word {
                        "hidden" => f.meta.attr & attr::HIDDEN != 0,
                        "system" => f.meta.attr & attr::SYSTEM != 0,
                        "read-only" => f.meta.attr & attr::READ_ONLY != 0,
                        "empty" => {
                            if f.folder() {
                                f.kids == 0
                            } else {
                                f.size == 0
                            }
                        }
                        "folder" => f.folder(),
                        w => panic!("{w}"),
                    },
                    "path" if matches!(t, Test::Like(_)) => {
                        let Test::Like(p) = t else { unreachable!() };
                        self.path(p, &f.path, false)
                    }
                    "ext" if matches!(t, Test::Like(p) if !p.has_wildcards()) => f.ext().is_some_and(|e| fold(e) == fold(word.trim_start_matches('.'))),
                    k => match self.value(Key::read(k).unwrap(), f) {
                        Some(v) => Matcher::new(t, &self.now).matches(&v),
                        None => *t == Test::Empty,
                    },
                }
            }),
            q => panic!("{q:?}"),
        }
    }
}

const NAMES: &[&str] = &[
    "a",
    "ab",
    "Readme.md",
    "README",
    "img1.png",
    "IMG10.PNG",
    "img2.jpg",
    "Café.txt",
    "cafe",
    "Work",
    "work",
    "Umodo",
    "umodo-core",
    "src",
    "main.rs",
    "日本語.txt",
    ".git",
    "one two.TXT",
    "no.ext.",
    "x",
];

fn world(rng: &mut fastrand::Rng) -> (Disk, Vec<File>) {
    let root = *rng.choice(&["C:/", "/", "C:/Work/Umodo", "/home/me"]).unwrap();
    let mut b = vec![Batch::default(), Batch::default()];
    let mut dirs = vec![(root.trim_end_matches('/').to_string(), 1u32)];
    let mut seen = std::collections::HashSet::new();
    for n in 0..rng.usize(5..160) {
        let (at, key) = rng.choice(&dirs).unwrap().clone();
        let folder = rng.u8(..3) == 0;
        let name = *rng.choice(NAMES).unwrap();
        if !seen.insert(format!("{at}/{name}")) {
            continue;
        }
        let size = match rng.u8(..6) {
            0 => 0,
            1 => rng.u64(..10_000),
            2 => rng.u64(..1 << 34),
            3 => 1024,
            _ => rng.u64(..3_000_000),
        };
        let time = if rng.u8(..9) == 0 { 0 } else { 1_798_286_400 - rng.u32(..40_000_000) / rng.u32(1..1000) };
        let own = if folder { n as u32 + 10 } else { NONE };
        rng.choice(&mut b).unwrap().push(
            key,
            own,
            name.as_bytes(),
            Meta { size: if folder { 0 } else { size }, time, made: time / 2, attr: u16::from(folder) | [0, 0, 2, 4, 8][rng.usize(..5)], id: n as u32 + 1 },
        );
        if folder {
            dirs.push((format!("{at}/{name}"), own));
        }
    }
    let mut d = build(About { root: root.into(), ..Default::default() }, 1, Meta { attr: 1, ..Default::default() }, Numbers::Any, b);
    // Some of it comes and goes later.
    for _ in 0..rng.usize(..30) {
        let all: Vec<u32> = (0..d.len() as u32).filter(|e| d.is_there(*e)).collect();
        let (e, f) = (*rng.choice(&all).unwrap(), *rng.choice(&all).unwrap());
        let mut out = Changed::default();
        match rng.u8(..4) {
            0 => d.remove(e, &mut out),
            1 if d.is_folder(f) => drop(d.rename(e, f, rng.choice(NAMES).unwrap().as_bytes(), &mut out)),
            _ if d.is_folder(f) => {
                let folder = rng.bool();
                d.put(
                    f,
                    rng.choice(NAMES).unwrap().as_bytes(),
                    Meta { size: if folder { 0 } else { rng.u64(..1 << 33) }, time: 1_798_000_000, made: 0, attr: u16::from(folder), id: 9 },
                    &mut out,
                );
            }
            _ => {}
        }
    }
    let files = (0..d.len() as u32)
        .filter(|e| d.is_there(*e))
        .map(|e| File {
            path: {
                let p = d.path(e);
                if p.ends_with('/') { p[..p.len() - 1].into() } else { p }
            },
            size: d.size(e),
            meta: d.meta(e),
            kids: d.kids(e).len(),
        })
        .collect();
    (d, files)
}

fn term(rng: &mut fastrand::Rng, deep: usize) -> String {
    let mut pick = |l: &[&str]| rng.choice(l).unwrap().to_string();
    let name = pick(NAMES).trim_end_matches('.').replace(' ', "");
    let word = pick(&["a", "e", "img", "IMG", "readme", "cafe", "é", "work", "umodo", "1", ".png", "txt", "日", "語", "zzz", "-", "x", "main"]);
    let sizes = pick(&[">1kb", "<2mb", "1kb", "0", ">=1024", "1kb..1gb", ">4gb", "empty", "small", "=1024", "<=0", "*", "\"\"", ">5gb", "12*", "<>"]);
    let times =
        pick(&["today", "yesterday", "<2h", ">30d", "last-week", "2026", ">2026-06", "<2026-06-15", "2026-01..2026-08", "\"\"", "*", "<=1y", "this-month"]);
    let count = pick(&["0", "1", "2", ">1", "<3", ">=2", "1..3", "=4", "*", "\"\""]);
    match rng.u8(..if deep > 0 { 34 } else { 24 }) {
        0..=2 => word,
        3 => format!("*{word}*"),
        4 => format!("{word}*"),
        5 => format!("*{word}"),
        6 => name.replacen(|c: char| c.is_ascii_alphabetic(), "?", 1),
        7 => format!("{}*{}", name.chars().take(1).collect::<String>(), name.chars().last().unwrap()),
        8 => rng
            .choice(&[
                "work/",
                "/work",
                "umodo/a",
                "work/umodo",
                "C:/Work",
                "c:\\work\\",
                "/home",
                "rk/um",
                "Work/*",
                "work/*.png",
                "**/work/*",
                "work/**/a*",
                "/home/*",
                "/work/*",
                "/*a/*",
                "C:/*",
                "*/a",
                "src/?",
                "/",
                "w*/u*",
                "work/**",
                "a**b",
                "C:/Work/Umodo/src",
                "C:/work/umodo/a",
                "C:/w*/umodo",
                "C:\\Work\\um",
                "D:/Work",
                "/home/me/work",
                "/home/me/w*",
                "/home/**/x",
                "**/x",
            ])
            .unwrap()
            .to_string(),
        9 => format!("size:{sizes}"),
        10 => format!("{}:{times}", rng.choice(&["dm", "dc", "modified"]).unwrap()),
        11 => format!("ext:{}", rng.choice(&["png", "png;jpg", ".md", "TXT", "p*", "*", "\"\"", ">m"]).unwrap()),
        12 => rng.choice(&["@file", "@folder", "@disk", "@image", "@note", "@code;image", "file:", "folder:"]).unwrap().to_string(),
        13 => format!("depth:{count}"),
        14 => format!("name-length:{count}"),
        15 => format!("children:{count}"),
        16 => format!("is:{}", rng.choice(&["hidden", "system", "empty", "folder", "read-only", "hidden;system"]).unwrap()),
        17 => {
            let at = ["work", "C:/Work", "/home/me", "C:\\", "umodo/src", "w*", "/", "/home", "work/", "a", "c:/work/**/src"];
            let whole = ["C:/Work/Umodo", "C:/work/umodo/src", "/home/me/work", "C:/*/umodo", "/home/m*", "D:/", "D:/Work"];
            // What is right in a folder, as lists of files ask for it.
            let deep = if rng.bool() { format!(" depth:{count}") } else { String::new() };
            format!("<in:{}{deep}>", if rng.bool() { rng.choice(at).unwrap() } else { rng.choice(whole).unwrap() })
        }
        18 => format!("path:{}", rng.choice(&["work", "work/umodo", "ome/m", "*/src/*", "umodo\\"]).unwrap()),
        19 => format!("{}:{word}", rng.choice(&["word", "start", "end", "whole", "case", "accents", "name", "stem", "parent-name"]).unwrap()),
        20 => format!("{}:{name}", rng.choice(&["word", "whole", "case", "stem", "name", "start"]).unwrap()),
        21 => format!("regex:{}", rng.choice(&["^img[0-9]+", "\\.PNG$", "^.$", "a.*e"]).unwrap()),
        22 => rng.choice(&["=size > 1mb", "=size / length > 500", "=children = 2", "=has(ext) and depth > 2", "=length(name) = 4"]).unwrap().to_string(),
        23 => rng.choice(&["name:>m", "stem:<c", "parent-name:*", "name:a;b", "parent-name:>k", "name:\"\"", "path:*"]).unwrap().to_string(),
        24 | 25 => format!("!{}", term(rng, deep - 1)),
        26 | 27 => format!("<{} | {}>", term(rng, deep - 1), term(rng, deep - 1)),
        28 => format!("<{} {}>", term(rng, deep - 1), term(rng, deep - 1)),
        _ => format!(
            "{}({} {})",
            rng.choice(&["parent", "child", "sibling", "relative", "ancestor", "descendant"]).unwrap(),
            term(rng, deep - 1),
            if rng.bool() { term(rng, 0) } else { String::new() }
        ),
    }
}

#[test]
fn every_way_to_search_says_the_same() {
    let more: u64 = std::env::var("MORE").ok().and_then(|m| m.parse().ok()).unwrap_or(1);
    let t: Vec<_> = (0..8u64)
        .map(|k| {
            std::thread::spawn(move || {
                let (mut tried, mut some) = (0usize, 0usize);
                for w in 0..5 * more {
                    let mut rng = fastrand::Rng::with_seed(k * 10_000 + w);
                    let (d, files) = world(&mut rng);
                    let plain = Plain {
                        all: &files,
                        by: files.iter().enumerate().map(|(i, f)| (f.path.as_str(), i)).collect(),
                        now: Now::fixed("2026-12-26T12:00:00Z"),
                    };
                    for _ in 0..60 {
                        let text = (0..rng.usize(1..4)).map(|_| term(&mut rng, 2)).collect::<Vec<_>>().join(" ");
                        let s = parse(&text);
                        let plan = Plan::new(&s, &plain.now);
                        let found: Vec<String> = {
                            let mut v: Vec<String> = d.find(&plan).iter().map(|e| d.path(e)).collect();
                            v.sort();
                            v
                        };
                        let single: Vec<String> = {
                            let mut v: Vec<String> = (0..d.len() as u32).filter(|e| d.fits(&plan, *e)).map(|e| d.path(e)).collect();
                            v.sort();
                            v
                        };
                        // As a search does it: from the lists of a few folders, where these can tell.
                        let quick: Vec<String> = {
                            let f = search(&[&d], &plan, Sort::default(), &OnlyFiles, None);
                            let mut v: Vec<String> = f.on[0].iter().map(|e| d.path(e)).collect();
                            assert_eq!(v.len(), f.total);
                            v.sort();
                            // What is in a folder that was found too counts once.
                            let l: HashSet<&str> = v.iter().map(|p| p.trim_end_matches('/')).collect();
                            let twice = |p: &str| std::iter::successors(p.rsplit_once('/'), |x| x.0.rsplit_once('/')).any(|x| l.contains(x.0));
                            let size: u64 = files.iter().filter(|f| l.contains(f.path.as_str()) && !twice(&f.path)).map(|f| f.size).sum();
                            assert_eq!(f.size(&[&d]), Some(size), "the size of all: {text}");
                            v
                        };
                        let want: Vec<String> = {
                            let mut v: Vec<String> = files
                                .iter()
                                .filter(|f| plain.fits(&s.query, f))
                                .map(|f| if f.path.contains('/') { f.path.clone() } else { format!("{}/", f.path) })
                                .collect();
                            v.sort();
                            v
                        };
                        let show = || format!("world {k}/{w}: {text}\n{:?}\nroot {}", s.query, d.about.root);
                        assert_eq!(single, want, "one by one, {}", show());
                        assert_eq!(found, want, "all at once, {}", show());
                        assert_eq!(quick, want, "the quickest way, {}", show());
                        tried += 1;
                        some += usize::from(!want.is_empty() && want.len() < files.len());
                    }
                }
                (tried, some)
            })
        })
        .collect();
    let (a, b) = t.into_iter().map(|t| t.join().unwrap()).fold((0, 0), |a, b| (a.0 + b.0, a.1 + b.1));
    assert!(b * 3 > a, "only {b} of {a} searches told anything apart");
}

/// A disk with 100,000 folders in 300, and two files in each.
fn large(root: &str) -> Disk {
    let mut b = Batch::default();
    let file = |size: u64| Meta { size, time: 1_798_000_000, made: 1_798_000_000, attr: 0, id: 7 };
    let folder = Meta { attr: attr::FOLDER, ..file(0) };
    for a in 0..300u32 {
        b.push(1, 10 + a, format!("part {a}").as_bytes(), folder);
    }
    for n in 0..100_000u32 {
        b.push(10 + n % 300, 1000 + n, format!("folder {n}").as_bytes(), folder);
        b.push(1000 + n, NONE, format!("notes {n}.txt").as_bytes(), file(n as u64));
        b.push(1000 + n, NONE, b"picture.png", file(5000));
    }
    build(About { root: root.into(), ..Default::default() }, 1, Meta { attr: attr::FOLDER, ..Default::default() }, Numbers::Any, vec![b])
}

/// Programs keep many searches open. Each takes the memory of what it has found, and only looks where that can be.
#[test]
fn a_small_result_takes_little() {
    let (c, t) = (large("C:/"), large("T:/"));
    let disks = [&c, &t];
    let now = Now::fixed("2026-12-26T12:00:00Z");
    let seek = |text: &str| {
        let f = search(&disks, &Plan::read(text, &now), Sort { folders_first: true, ..Sort::default() }, &OnlyFiles, None);
        let rows: Vec<String> = f.rows(&disks, 0..50).unwrap().iter().map(|h| disks[h.disk].path(h.entry)).collect();
        (f, rows)
    };
    let (none, _) = seek("nothing is called that");
    assert!(none.total == 0 && none.memory() < 1000, "{}", none.memory());
    let (few, rows) = seek("\"folder 7777\" T:/");
    assert_eq!(rows[0], "T:/part 277/folder 7777");
    assert!(few.total == 11 && few.memory() < 1000, "{} {}", few.total, few.memory());
    let (many, _) = seek("png");
    assert!(many.total == 200_000 && many.memory() < 600_000, "{}", many.memory());
    // A folder is read from its own list, and a disk that isn't asked about isn't looked at.
    let start = std::time::Instant::now();
    for n in 0..2000 {
        let (f, rows) = seek(&format!("in:\"C:/part {}/folder {n}\" depth:3", n % 300));
        assert!(f.total == 2 && f.memory() < 1000, "{} {}", f.total, f.memory());
        assert_eq!(rows, [format!("C:/part {}/folder {n}/notes {n}.txt", n % 300), format!("C:/part {}/folder {n}/picture.png", n % 300)]);
    }
    let quick = start.elapsed() / 2000;
    let start = std::time::Instant::now();
    (0..20).for_each(|n| assert_eq!(c.find(&Plan::read(&format!("in:\"C:/part {n}/folder {n}\" depth:3"), &now)).count(), 2));
    let all = start.elapsed() / 20;
    println!("a folder: {quick:?}, going past all files: {all:?}");
    assert!(quick * 10 < all, "{quick:?} {all:?}");
    // Folders with too much in them are found by going past all files, and it is the same.
    for (text, total) in [
        ("in:\"C:/part 7\"", Some(334 * 3)),
        ("in:C:/", Some(300_300)),
        ("\"C:/part 7\"", None),
        ("in:D:/", Some(0)),
        ("in:case:\"C:/part 7\"", Some(334 * 3)),
        ("in:case:\"C:/Part 7\"", Some(0)),
    ] {
        let f = seek(text).0;
        let want: usize = disks.iter().map(|d| d.find(&Plan::read(text, &now)).count()).sum();
        assert_eq!(f.total, want, "{text}");
        assert!(total.is_none_or(|t| t == want), "{text}: {want}");
    }
}

/// The rows of a list, any stretch of them, over several disks.
#[test]
fn rows_in_every_order() {
    use seekore::found::{By, Hit};
    let now = Now::fixed("2026-12-26T12:00:00Z");
    for seed in 0..60 {
        let mut rng = fastrand::Rng::with_seed(seed);
        let worlds: Vec<(Disk, Vec<File>)> = (0..rng.usize(1..4)).map(|_| world(&mut rng)).collect();
        let disks: Vec<&Disk> = worlds.iter().map(|w| &w.0).collect();
        for by in [By::Name, By::Path, By::Ext, By::Size, By::Modified, By::Created] {
            for (down, folders_first) in [(false, false), (true, false), (false, true), (true, true)] {
                let text = *rng.choice(&["", "a", "!img", "@file", "size:>1mb", "zzz"]).unwrap();
                let plan = Plan::read(text, &now);
                let f = search(&disks, &plan, Sort { by, down, folders_first }, &OnlyFiles, None);
                // Everything at once, in the order that the list says.
                let all = f.rows(&disks, 0..usize::MAX).unwrap();
                assert_eq!((all.len(), all.iter().collect::<std::collections::HashSet<_>>().len()), (f.total, f.total));
                assert!(all.iter().all(|h| f.on[h.disk].get(h.entry)));
                let name = |h: &Hit| disks[h.disk].name(h.entry).into_owned();
                let folder = |h: &Hit| disks[h.disk].is_folder(h.entry);
                for w in all.windows(2) {
                    let (a, b) = (&w[0], &w[1]);
                    let (x, y) = (disks[a.disk].meta(a.entry), disks[b.disk].meta(b.entry));
                    if folders_first && folder(a) != folder(b) {
                        assert!(folder(a));
                        continue;
                    }
                    let ext = |h: &Hit| if folder(h) { String::new() } else { fold(name(h).rsplit_once('.').filter(|x| !x.0.is_empty()).map_or("", |x| x.1)) };
                    let up = |h: &Hit| disks[h.disk].parent(h.entry).map(|p| disks[h.disk].path(p)).unwrap_or_default();
                    let o = match by {
                        By::Name => umodo_formats::query::natural(&fold(&name(a)), &fold(&name(b))),
                        By::Size => x.size.cmp(&y.size),
                        By::Modified => x.time.cmp(&y.time),
                        By::Created => x.made.cmp(&y.made),
                        By::Ext => ext(a).cmp(&ext(b)),
                        By::Path if a.disk == b.disk => {
                            let (p, q) = (up(a), up(b));
                            let (p, q): (Vec<&str>, Vec<&str>) = (p.trim_end_matches('/').split('/').collect(), q.trim_end_matches('/').split('/').collect());
                            p.iter()
                                .zip(&q)
                                .map(|(x, y)| umodo_formats::query::natural(&fold(x), &fold(y)).then(x.cmp(y)))
                                .find(|o| o.is_ne())
                                .unwrap_or(p.len().cmp(&q.len()))
                        }
                        By::Path => std::cmp::Ordering::Equal,
                    };
                    let o = if down { o.reverse() } else { o };
                    // What is the same stands by its name; the disk itself is in no folder.
                    let top = |h: &Hit| disks[h.disk].parent(h.entry).is_none();
                    let same = by != By::Name && o.is_eq() && a.disk == b.disk && !(by == By::Path && (top(a) || top(b)));
                    assert!(
                        if same { umodo_formats::query::natural(&fold(&name(a)), &fold(&name(b))).is_le() } else { o.is_le() },
                        "seed {seed} {by:?} down {down} folders first {folders_first}: {} and {}",
                        disks[a.disk].path(a.entry),
                        disks[b.disk].path(b.entry)
                    );
                }
                // Any stretch of it is the same.
                for _ in 0..4 {
                    let f = search(&disks, &plan, Sort { by, down, folders_first }, &OnlyFiles, None);
                    for _ in 0..3 {
                        let a = rng.usize(..all.len() + 2);
                        let b = a + rng.usize(..20);
                        assert_eq!(f.rows(&disks, a..b).unwrap(), all[a.min(all.len())..b.min(all.len())], "seed {seed} {by:?} {a}..{b}");
                    }
                }
                // Where each of them is, whether all of them are in order already or only the first ones.
                let f = search(&disks, &plan, Sort { by, down, folders_first }, &OnlyFiles, None);
                assert!(f.rows(&disks, 0..1).is_some() && f.is_ready(0..1.min(all.len())));
                for _ in 0..all.len().min(20) {
                    let n = rng.usize(..all.len());
                    assert_eq!(f.row_of(&disks, all[n]), Some(n), "seed {seed} {by:?} down {down} folders first {folders_first}");
                }
                let f = search(&disks, &plan, Sort { by, down, folders_first }, &OnlyFiles, None);
                assert!(f.is_ready(0..0) && (all.is_empty() || !f.is_ready(0..1)));
                f.rows(&disks, 0..2);
                f.order_all(&disks);
                assert!(f.is_ready(0..usize::MAX) && f.rows(&disks, 0..usize::MAX).unwrap() == all);
            }
        }
        // Copies, single ones, one of each.
        let names = |text: &str| {
            let f = search(&disks, &Plan::read(text, &now), Sort::default(), &OnlyFiles, None);
            f.rows(&disks, 0..usize::MAX).unwrap().iter().map(|h| fold(&disks[h.disk].name(h.entry))).collect::<Vec<_>>()
        };
        let mut n: HashMap<String, usize> = HashMap::new();
        names("@file").into_iter().for_each(|x| *n.entry(x).or_default() += 1);
        let mut want: Vec<String> = n.iter().filter(|x| *x.1 > 1).flat_map(|x| vec![x.0.clone(); *x.1]).collect();
        want.sort_by(|a, b| umodo_formats::query::natural(a, b));
        assert_eq!(names("@file dupe:name"), want, "seed {seed}");
        assert_eq!(names("@file distinct:name").len(), n.len());
        assert_eq!(names("@file unique:name").len(), n.values().filter(|c| **c == 1).count());
        assert_eq!(names("count:3").len(), names("").len().min(3));
    }
}
