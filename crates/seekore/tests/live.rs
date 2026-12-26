//! Files come, change, move and go, and a moment later the index has to say the same as the disk.
//!
//! `LIVE_DIR` is where this happens (the folder for temporary files if it isn't given), `MORE` how many times as much of it.

mod common;

use common::{Place, agree, index, more, step};
use seekore::scan::Options;
use seekore::watch::{Keeper, News, State};
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

#[test]
fn files_come_and_go() {
    come_and_go(0..4, None);
}

/// Disks on other computers, and systems that say nothing: everything is compared again and again.
#[test]
fn nobody_tells() {
    come_and_go(4..6, Some(Duration::from_millis(100)));
}

fn come_and_go(which: std::ops::Range<u64>, poll: Option<Duration>) {
    let work: Vec<_> = which
        .map(|n| {
            std::thread::spawn(move || {
                let p = Place::new(&format!("go{n}"));
                let mut rng = fastrand::Rng::with_seed(n + 100 * more() as u64);
                (0..20).for_each(|_| drop(step(&p, &mut rng)));
                let told = Arc::new(AtomicUsize::new(0));
                let t = told.clone();
                let k = Keeper::start(&p.root(), Options { poll, ..Default::default() }, None, move |_, n| {
                    if matches!(n, News::Changed(_)) {
                        t.fetch_add(1, Relaxed);
                    }
                })
                .unwrap();
                assert_eq!(k.kept.wait(Duration::from_secs(20)), State::Ready);
                let mut times = vec![];
                for _ in 0..12 * more() {
                    let n = if rng.bool() { rng.usize(1..4) } else { rng.usize(4..150) };
                    let what: Vec<String> = (0..n)
                        .map(|_| {
                            if rng.u8(..40) == 0 {
                                std::thread::sleep(Duration::from_millis(rng.u64(..60)));
                            }
                            step(&p, &mut rng)
                        })
                        .collect();
                    times.push(agree(&k.kept, &p, &what).as_millis());
                }
                assert!(told.load(Relaxed) > 0);
                times.sort_unstable();
                println!("{}: up to date after {} ms (half of them), {} ms (the slowest)", k.kept.root, times[times.len() / 2], times.last().unwrap());
            })
        })
        .collect();
    work.into_iter().for_each(|w| w.join().unwrap());
}

/// What happens while nobody watches is found out the next time.
#[test]
fn while_it_was_off() {
    let p = Place::new("off");
    let mut rng = fastrand::Rng::with_seed(7);
    let file = p.all.join("kept.idx");
    (0..60).for_each(|_| drop(step(&p, &mut rng)));
    for round in 0..6 * more() {
        let how: Arc<Mutex<Vec<News>>> = Default::default();
        let h = how.clone();
        let k = Keeper::start(&p.root(), Options::default(), Some(file.clone()), move |_, n| h.lock().unwrap().push(n.clone())).unwrap();
        assert_eq!(k.kept.wait(Duration::from_secs(20)), State::Ready);
        agree(&k.kept, &p, &[format!("round {round}")]);
        if round > 0 {
            assert!(matches!(how.lock().unwrap()[0], News::Again), "what was kept is there at once");
            #[cfg(windows)]
            if k.kept.disk().about.system == "NTFS" {
                assert_eq!(k.kept.progress.entries.load(Relaxed), 0, "it was read again, though the journal knows what has changed");
            }
        }
        let what: Vec<String> = (0..20).map(|_| step(&p, &mut rng)).collect();
        agree(&k.kept, &p, &what);
        drop(k);
        (0..rng.usize(..80)).for_each(|_| drop(step(&p, &mut rng)));
    }
}

/// On Windows, a folder can't be moved for the moment in which anybody has something in it open.
fn moved(from: &Path, to: &Path) {
    let start = Instant::now();
    while let Err(e) = std::fs::rename(from, to) {
        assert!(start.elapsed() < Duration::from_secs(5), "{from:?} can't be moved: {e}");
        std::thread::sleep(Duration::from_millis(10));
    }
}

/// The whole folder goes away and comes back, like a disk that is pulled out and put in again.
#[test]
fn gone_and_back() {
    let p = Place::new("back");
    let mut rng = fastrand::Rng::with_seed(3);
    (0..60).for_each(|_| drop(step(&p, &mut rng)));
    let k = Keeper::start(&p.root(), Options::default(), None, |_, _| {}).unwrap();
    for _ in 0..2 {
        assert_eq!(k.kept.wait(Duration::from_secs(20)), State::Ready);
        agree(&k.kept, &p, &[]);
        let n = k.kept.disk().count();
        let away = p.all.join("away");
        moved(&p.root, &away);
        let start = Instant::now();
        while !matches!(k.kept.state(), State::Away(_)) {
            assert!(start.elapsed() < Duration::from_secs(20), "it doesn't notice that the folder is gone");
            std::thread::sleep(Duration::from_millis(20));
        }
        println!("{}: missed after {} ms", k.kept.root, start.elapsed().as_millis());
        // What was there can still be found.
        assert_eq!(k.kept.disk().count(), n);
        moved(&away, &p.root);
        (0..5).for_each(|_| drop(step(&p, &mut rng)));
        let start = Instant::now();
        while k.kept.state() != State::Ready {
            assert!(start.elapsed() < Duration::from_secs(20), "it doesn't notice that the folder is back");
            std::thread::sleep(Duration::from_millis(20));
        }
        println!("{}: back after {} ms", k.kept.root, start.elapsed().as_millis());
        (0..20).for_each(|_| drop(step(&p, &mut rng)));
    }
}

/// Folders that are left out, also when something is moved into them and out again.
#[test]
fn what_is_left_out() {
    let p = Place::new("skip");
    let w = |a: &str| std::fs::create_dir_all(p.root.join(a)).unwrap();
    let f = |a: &str| std::fs::write(p.root.join(a), b"x").unwrap();
    w("src/node_modules/a");
    f("src/node_modules/a/1");
    f("src/2");
    w("not this");
    f("not this/3");
    w("this/not this");
    f("this/not this/4");
    let skip = vec!["node_modules".to_string(), format!("{}/Not This", p.root())];
    let k = Keeper::start(&p.root(), Options { skip, ..Default::default() }, None, |_, _| {}).unwrap();
    assert_eq!(k.kept.wait(Duration::from_secs(20)), State::Ready);
    let now = |want: &[&str]| {
        let start = Instant::now();
        loop {
            let i: Vec<String> = index(&k.kept.disk()).into_keys().map(|p| p[k.kept.root.len() + 1..].to_string()).collect();
            if i == want {
                break;
            }
            assert!(start.elapsed() < Duration::from_secs(5), "{i:?} instead of {want:?}");
            std::thread::sleep(Duration::from_millis(20));
        }
    };
    now(&["src", "src/2", "this", "this/not this", "this/not this/4"]);
    f("src/node_modules/a/5");
    f("src/6");
    now(&["src", "src/2", "src/6", "this", "this/not this", "this/not this/4"]);
    std::fs::rename(p.root.join("src/node_modules"), p.root.join("src/modules")).unwrap();
    now(&["src", "src/2", "src/6", "src/modules", "src/modules/a", "src/modules/a/1", "src/modules/a/5", "this", "this/not this", "this/not this/4"]);
    std::fs::rename(p.root.join("this/not this"), p.root.join("this/node_modules")).unwrap();
    now(&["src", "src/2", "src/6", "src/modules", "src/modules/a", "src/modules/a/1", "src/modules/a/5", "this"]);
    std::fs::rename(p.root.join("this/node_modules/4"), p.root.join("this/4")).unwrap();
    now(&["src", "src/2", "src/6", "src/modules", "src/modules/a", "src/modules/a/1", "src/modules/a/5", "this", "this/4"]);
}
