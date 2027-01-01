//! Searches that stay open while files change: they have to show the same as a new search, and as plain asking of each file.
//!
//! `LIVE_DIR` and `MORE` as in `live.rs`.

mod common;

use common::{Place, agree, more, step};
use seekore::find::OnlyFiles;
use seekore::found::{By, Sort};
use seekore::plan::Plan;
use seekore::seeker::{Seeker, Setup};
use seekore::watch::State;
use std::collections::BTreeSet;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use std::time::{Duration, Instant};
use umodo_formats::time::Now;

const SEARCHES: &[&str] = &[
    "a",
    "png",
    "ext:png",
    "file:",
    "folder:",
    "empty:",
    "folder: size:>2kb",
    "size:>3kb",
    "size:<1kb file:",
    "path:work",
    "work png",
    "!a",
    "one two",
    "\"long name\"",
    "日本",
    "cafe",
    "hidden:",
    "d1 | d2",
    "dupe:name",
    "unique:name",
    "count:5 d",
    "regex:^d[0-9]+$",
    "dm:today file:",
    "parent:(empty:)",
    "child:(ext:png)",
    "path:hidden size:>1kb",
    "depth:>9",
    "len:>20",
    "children:>2",
    "path:a/b",
    "!folder: !ext:png",
];

#[test]
fn open_searches() {
    let (p, q) = (Place::new("s1"), Place::new("s2"));
    let mut rng = common::random(11);
    (0..60).for_each(|_| drop((step(&p, &mut rng), step(&q, &mut rng))));
    let dir = p.all.join("index");
    let s = Seeker::start(Setup { dir: Some(dir.clone()), roots: vec![p.root(), q.root()], ..Default::default() }, |_, _| {}).unwrap();
    assert!(s.wait(Duration::from_secs(20)));
    let told = Arc::new(AtomicUsize::new(0));
    let sorts = [By::Name, By::Path, By::Size, By::Modified, By::Ext];
    let lives: Vec<_> = SEARCHES
        .iter()
        .enumerate()
        .map(|(i, text)| {
            let t = told.clone();
            s.live(
                |now: &Now| Plan::read(text, now),
                Sort { by: sorts[i % 5], down: i % 3 == 0, folders_first: i % 4 == 0 },
                Arc::new(OnlyFiles),
                move |_| {
                    t.fetch_add(1, Relaxed);
                },
            )
        })
        .collect();
    let mut times = vec![];
    for round in 0..15 * more() {
        let n = if rng.bool() { rng.usize(1..4) } else { rng.usize(4..60) };
        let what: Vec<String> = (0..n).map(|i| step(if i % 3 == 0 { &q } else { &p }, &mut rng)).collect();
        let disks = s.disks();
        agree(&disks[0], &p, &what);
        agree(&disks[1], &q, &what);
        let start = Instant::now();
        // The index is right; the open searches follow within a moment.
        loop {
            let wrong: Vec<String> = SEARCHES
                .iter()
                .zip(&lives)
                .filter_map(|(text, l)| {
                    let new = s.search(&Plan::read(text, &Now::here()), Sort::default(), &OnlyFiles, None);
                    let all = l.rows(0..usize::MAX);
                    let shown: BTreeSet<String> = all.iter().map(|r| r.path.clone()).collect();
                    let want: BTreeSet<String> = s.with(|d| new.rows(d, 0..usize::MAX).unwrap_or_default().iter().map(|h| d[h.disk].path(h.entry)).collect());
                    // Which five of them are shown depends on the order.
                    let ok = l.total() == new.total && all.len() == new.total && (shown == want || text.starts_with("count:"));
                    (!ok).then(|| {
                        format!(
                            "{text}: {} shown, {} fit; not shown {:?}; wrongly shown {:?}",
                            l.total(),
                            new.total,
                            want.difference(&shown).take(3).collect::<Vec<_>>(),
                            shown.difference(&want).take(3).collect::<Vec<_>>()
                        )
                    })
                })
                .collect();
            if wrong.is_empty() {
                break;
            }
            assert!(start.elapsed() < Duration::from_secs(8), "round {round}:\n{}\nafter:\n{}", wrong.join("\n"), what.join("\n"));
            std::thread::sleep(Duration::from_millis(5));
        }
        times.push(start.elapsed().as_millis());
    }
    // Rows are in the order that was asked for.
    for (i, l) in lives.iter().enumerate() {
        let rows = l.rows(0..usize::MAX);
        let (down, by) = (i % 3 == 0, sorts[i % 5]);
        if i % 4 != 0 && matches!(by, By::Size | By::Modified) {
            let v: Vec<u64> = rows.iter().map(|r| if by == By::Size { r.size } else { r.time as u64 }).collect();
            assert!(v.is_sorted_by(|a, b| if down { a >= b } else { a <= b }), "{}: {v:?}", SEARCHES[i]);
        }
        // Each row knows where it is, unless not all are shown.
        if let Some((n, r)) = rows.iter().enumerate().nth(rows.len() / 2) {
            assert_eq!(l.row_of(r.hit), Some(n), "{}", SEARCHES[i]);
        }
    }
    times.sort_unstable();
    println!(
        "{} open searches: right after {} ms (half of the times), {} ms (the slowest); they were told {} times",
        lives.len(),
        times[times.len() / 2],
        times.last().unwrap(),
        told.load(Relaxed)
    );
    drop(lives);
    drop(s);
    // The next time, what was known is there at once.
    let start = Instant::now();
    let s = Seeker::start(Setup { dir: Some(dir), roots: vec![p.root(), q.root()], ..Default::default() }, |_, _| {}).unwrap();
    while s.count() < 5 {
        assert!(start.elapsed() < Duration::from_secs(5));
        std::thread::sleep(Duration::from_millis(1));
    }
    println!("{} files are there after {} ms", s.count(), start.elapsed().as_millis());
    assert!(s.wait(Duration::from_secs(20)));
    agree(&s.disks()[0], &p, &[]);
}

/// Somebody looks at some folders: they hear of what happens right in them, and of nothing else.
#[test]
fn folders_that_somebody_looks_at() {
    let p = Place::new("s4");
    for f in ["here/deeper", "there", "empty"] {
        std::fs::create_dir_all(p.root.join(f)).unwrap();
    }
    let s = Seeker::start(Setup { roots: vec![p.root()], ..Default::default() }, |_, _| {}).unwrap();
    assert!(s.wait(Duration::from_secs(20)));
    let told = Arc::new(AtomicUsize::new(0));
    let at = |f: &str| format!("{}/{f}", p.root().trim_end_matches('/'));
    let t = told.clone();
    let w = s.watch(vec![at("here"), at("empty"), at("later")], move || _ = t.fetch_add(1, Relaxed));
    // Once it is known that something is there, or that it is gone, the news of it go round right after, or not at all.
    let heard = |f: &str, there: bool, news: bool| {
        let start = Instant::now();
        while s.with(|d| d[0].at_path(&at(f)).is_some()) != there || news && told.load(Relaxed) == 0 {
            assert!(start.elapsed() < Duration::from_secs(8), "{f}");
            std::thread::sleep(Duration::from_millis(5));
        }
        std::thread::sleep(Duration::from_millis(50));
        assert!((told.swap(0, Relaxed) > 0) == news, "{f}");
    };
    std::fs::write(p.root.join("there/a.txt"), "a").unwrap();
    std::fs::write(p.root.join("here/deeper/a.txt"), "a").unwrap();
    heard("there/a.txt", true, false);
    heard("here/deeper/a.txt", true, false);
    std::fs::write(p.root.join("here/a.txt"), "a").unwrap();
    heard("here/a.txt", true, true);
    std::fs::remove_file(p.root.join("here/a.txt")).unwrap();
    heard("here/a.txt", false, true);
    // One that comes only now, and one that comes back.
    std::fs::create_dir(p.root.join("later")).unwrap();
    heard("later", true, true);
    std::fs::write(p.root.join("later/b.txt"), "b").unwrap();
    heard("later/b.txt", true, true);
    std::fs::remove_dir(p.root.join("empty")).unwrap();
    heard("empty", false, true);
    std::fs::create_dir(p.root.join("empty")).unwrap();
    heard("empty", true, true);
    std::fs::write(p.root.join("empty/c.txt"), "c").unwrap();
    heard("empty/c.txt", true, true);
    // Nobody looks any more.
    drop(w);
    std::fs::write(p.root.join("here/b.txt"), "b").unwrap();
    heard("here/b.txt", true, false);
}

/// A file that is still being written: nobody says how large it is by now, but a list that shows it can ask.
#[test]
fn looked_at_again() {
    use std::io::Write;
    let p = Place::new("s3");
    let s = Seeker::start(Setup { roots: vec![p.root()], ..Default::default() }, |_, _| {}).unwrap();
    assert!(s.wait(Duration::from_secs(20)));
    assert_eq!(s.disks()[0].state(), State::Ready);
    let mut f = std::fs::File::create(p.root.join("film.mkv")).unwrap();
    let l = s.live(|n: &Now| Plan::read("film", n), Sort::default(), Arc::new(OnlyFiles), |_| {});
    let start = Instant::now();
    while l.total() == 0 {
        assert!(start.elapsed() < Duration::from_secs(5));
        std::thread::sleep(Duration::from_millis(5));
    }
    for n in 1..20u64 {
        f.write_all(&[1; 1000]).unwrap();
        f.flush().unwrap();
        s.check(&[l.rows(0..1)[0].hit]);
        assert_eq!(l.rows(0..1)[0].size, n * 1000);
    }
}
