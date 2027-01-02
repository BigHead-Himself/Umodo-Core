//! Searches that are only begun later, by a thread that has the time; and whoever waits in front of a list, who doesn't stand in line
//! behind everybody else.
//!
//! `LIVE_DIR` as in `live.rs`.

mod common;

use common::Place;
use seekore::bits::Bits;
use seekore::disk::Disk;
use seekore::find::Others;
use seekore::found::{By, Sort};
use seekore::hurry::hurry;
use seekore::plan::Plan;
use seekore::seeker::{Seeker, Setup};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::Relaxed};
use std::sync::mpsc::channel;
use std::time::{Duration, Instant};
use umodo_formats::query::Query;

/// A search that asks this takes as long as somebody wants it to.
#[derive(Default)]
struct Slow {
    begun: AtomicUsize,
    goes_on: AtomicBool,
}

impl Others for Slow {
    fn all(&self, disk: &Disk, _: &Query) -> Bits {
        self.begun.fetch_add(1, Relaxed);
        until("somebody lets it go on", || self.goes_on.load(Relaxed));
        Bits::none(disk.len())
    }
    fn one(&self, _: &Disk, _: u32, _: &Query) -> bool {
        false
    }
}

fn until(what: &str, mut f: impl FnMut() -> bool) {
    let start = Instant::now();
    while !f() {
        assert!(start.elapsed() < Duration::from_secs(20), "never came true: {what}");
        std::thread::sleep(Duration::from_millis(2));
    }
}

fn seeker(p: &Place) -> Arc<Seeker> {
    let s = Seeker::start(Setup { dir: Some(p.all.join("index")), roots: vec![p.root()], ..Default::default() }, |_, _| {}).unwrap();
    assert!(s.wait(Duration::from_secs(20)));
    Arc::new(s)
}

const TEXTS: &str = "rating:5 | ext:txt";

#[test]
fn somebody_waits_in_front_of_a_list() {
    let p = Place::new("soon");
    (0..300).for_each(|n| std::fs::write(p.root.join(format!("{n}.txt")), "a").unwrap());
    let s = seeker(&p);
    let (slow, told) = (Arc::new(Slow::default()), Arc::new(AtomicUsize::new(0)));
    let t = told.clone();
    let l = s.live_soon(|now| Plan::read(TEXTS, now), Sort::default(), slow.clone(), move |_| _ = t.fetch_add(1, Relaxed));
    assert!(!l.has_begun() && l.version() == 0 && slow.begun.load(Relaxed) == 0, "nothing is searched before somebody begins");
    let other = l.clone();
    let begins = std::thread::spawn(move || other.begin());
    until("it searches", || slow.begun.load(Relaxed) == 1);
    // The index wants to take this in, and waits until the search is done.
    std::fs::write(p.root.join("late.txt"), "a").unwrap();
    std::thread::sleep(Duration::from_millis(400));
    let ((say, hear), at) = (channel(), s.clone());
    std::thread::spawn(move || say.send(hurry(|| at.count())));
    assert_eq!(hear.recv_timeout(Duration::from_secs(5)), Ok(301), "who is in a hurry waits behind somebody who waits");
    assert!(!l.has_begun());
    slow.goes_on.store(true, Relaxed);
    begins.join().unwrap();
    assert!(l.has_begun() && l.version() > 0);
    until("what came meanwhile isn't lost", || l.total() == 301);
    until("it was told", || told.load(Relaxed) > 0);

    // Whoever holds a list has it as it was, and others have the new one.
    let (was, version) = l.with(|f, v, _| (f.clone(), v)).unwrap();
    std::fs::write(p.root.join("later.txt"), "a").unwrap();
    until("one more", || l.total() == 302);
    assert!(was.total == 301 && l.version() > version);
    let rows = s.with(|d| was.rows(d, 0..999)).unwrap();
    assert!(rows.len() == 301 && l.rows(0..999).len() == 302);
}

#[test]
fn nobody_waits_any_more() {
    let p = Place::new("given-up");
    std::fs::write(p.root.join("a.txt"), "a").unwrap();
    let s = seeker(&p);
    let (slow, told) = (Arc::new(Slow::default()), Arc::new(AtomicUsize::new(0)));
    let t = told.clone();
    let l = s.live_soon(|now| Plan::read(TEXTS, now), Sort::default(), slow.clone(), move |_| _ = t.fetch_add(1, Relaxed));
    let other = l.clone();
    let begins = std::thread::spawn(move || other.begin());
    until("it searches", || slow.begun.load(Relaxed) == 1);
    l.give_up();
    slow.goes_on.store(true, Relaxed);
    begins.join().unwrap();
    // There is nothing to see, and nobody searches for it again.
    assert_eq!((l.version(), l.total(), l.rows(0..9).len()), (0, 0, 0));
    std::fs::write(p.root.join("b.txt"), "a").unwrap();
    until("the index has it", || s.count() == 3);
    assert_eq!((l.total(), told.load(Relaxed)), (0, 0));
}

/// A few folders are read by the thread that finds them, many by several.
#[test]
fn few_and_many_folders() {
    let p = Place::new("folders");
    let tree = |at: &std::path::Path, wide: usize| {
        for a in 0..wide {
            for b in 0..3 {
                let f = at.join(format!("f{a:03}/g{b}"));
                std::fs::create_dir_all(&f).unwrap();
                std::fs::write(f.join("x.txt"), "abc").unwrap();
            }
        }
    };
    tree(&p.root, 60);
    let s = seeker(&p);
    let same = || s.with(|d| common::index(d[0]) == common::disk(&p.root));
    assert!(same(), "many, when it begins");
    for (name, wide) in [("few", 2), ("many", 60)] {
        tree(&p.out.join(name), wide);
        std::fs::rename(p.out.join(name), p.root.join(name)).unwrap();
        until(name, same);
    }
    // By the folders that they are in, as people read paths; and in each by their names.
    let l = s.search(
        &Plan::read("file:", &umodo_formats::time::Now::here()),
        Sort { by: By::Path, down: false, folders_first: false },
        &seekore::find::OnlyFiles,
        None,
    );
    let paths: Vec<String> = s.with(|d| l.rows(d, 0..999).unwrap().iter().map(|h| d[h.disk].path(h.entry)).collect());
    assert_eq!(paths.len(), 122 * 3);
    let folder = |p: &String| p.rsplit_once('/').unwrap().0.to_string();
    let folders: Vec<String> = paths.iter().map(folder).collect();
    let mut sorted = folders.clone();
    sorted.sort_by(|a, b| a.split('/').cmp(b.split('/')));
    assert_eq!(folders, sorted);
}
