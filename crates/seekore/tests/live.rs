//! Files come, change, move and go, and a moment later the index has to say the same as the disk.
//!
//! `LIVE_DIR` is where this happens (the folder for temporary files if it isn't given), `MORE` how many times as much of
//! it, `SEED` a number that makes other things happen.

mod common;

use common::{Place, agree, index, more, random, step};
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
                let mut rng = random(n);
                (0..20).for_each(|_| drop(step(&p, &mut rng)));
                let told = Arc::new(AtomicUsize::new(0));
                let t = told.clone();
                p.look_around();
                let k = Keeper::start(&p.root(), Options { poll, ..Default::default() }, None, move |_, n| {
                    if matches!(n, News::Changed(_)) {
                        t.fetch_add(1, Relaxed);
                    }
                })
                .unwrap();
                assert_eq!(k.kept.wait(Duration::from_secs(60)), State::Ready);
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

/// Folders take each other's places, quicker than anybody can look: what is in one must never end up in another.
#[test]
fn taking_turns() {
    let work: Vec<_> = (0..3u64)
        .map(|n| {
            std::thread::spawn(move || {
                let p = Place::new(&format!("turns{n}"));
                let mut rng = random(n);
                std::fs::create_dir_all(p.root.join("c")).unwrap();
                let places: Vec<_> =
                    ["a", "b", "c/a", "c/b", "a/new 1/b", "b/a"].iter().map(|x| p.root.join(x)).chain((0..5).map(|i| p.out.join(i.to_string()))).collect();
                for (i, d) in places.iter().take(6).enumerate() {
                    std::fs::create_dir_all(d.join(format!("in {i}/deep"))).unwrap();
                    std::fs::write(d.join(format!("in {i}/deep/{i}")), vec![7; i]).unwrap();
                    std::fs::write(d.join(format!("own {i}")), b"x").unwrap();
                }
                p.look_around();
                let k = Keeper::start(&p.root(), Options::default(), None, |_, _| {}).unwrap();
                assert_eq!(k.kept.wait(Duration::from_secs(60)), State::Ready);
                for _ in 0..30 * more() {
                    let what: Vec<String> = (0..rng.usize(1..60)).map(|_| turn(&places, &mut rng)).collect();
                    agree(&k.kept, &p, &what);
                }
            })
        })
        .collect();
    work.into_iter().for_each(|w| w.join().unwrap());
}

fn turn(places: &[std::path::PathBuf], rng: &mut fastrand::Rng) -> String {
    if rng.u8(..10) == 0 {
        std::thread::sleep(Duration::from_millis(rng.u64(..40)));
    }
    let a = rng.choice(places).unwrap();
    // One that is taken already is refused.
    let free: Vec<_> = places.iter().filter(|p| !p.exists()).collect();
    let b = rng.choice(free).unwrap_or(a);
    let new = a.join(format!("new {}", rng.u8(..5)));
    match rng.u8(..8) {
        0 => format!("write {new:?}: {}", std::fs::write(&new, b"new").is_ok()),
        1 => format!("remove {new:?}: {}", std::fs::remove_file(&new).or_else(|_| std::fs::remove_dir_all(&new)).is_ok()),
        2 => format!("mkdir {new:?}: {}", a.exists() && std::fs::create_dir_all(new.join("er")).is_ok()),
        _ => format!("move {a:?} to {b:?}: {}", !b.exists() && std::fs::rename(a, b).is_ok()),
    }
}

/// What changes while everything is read for the first time isn't lost either, nor what changes right after it.
#[test]
fn from_the_first_moment() {
    let work: Vec<_> = (0..4u64)
        .map(|n| {
            std::thread::spawn(move || {
                let p = Place::new(&format!("first{n}"));
                let mut rng = random(10 + n);
                (0..40).for_each(|_| drop(step(&p, &mut rng)));
                for _ in 0..8 * more() {
                    p.look_around();
                    let k = Keeper::start(&p.root(), Options::default(), None, |_, _| {}).unwrap();
                    std::thread::sleep(Duration::from_micros(rng.u64(..3000)));
                    let what: Vec<String> = (0..rng.usize(1..30)).map(|_| step(&p, &mut rng)).collect();
                    agree(&k.kept, &p, &what);
                }
            })
        })
        .collect();
    work.into_iter().for_each(|w| w.join().unwrap());
}

/// What happens while nobody watches is found out the next time.
#[test]
fn while_it_was_off() {
    let p = Place::new("off");
    let mut rng = random(7);
    let file = p.all.join("kept.idx");
    (0..60).for_each(|_| drop(step(&p, &mut rng)));
    for round in 0..6 * more() {
        let how: Arc<Mutex<Vec<News>>> = Default::default();
        let h = how.clone();
        p.look_around();
        let k = Keeper::start(&p.root(), Options::default(), Some(file.clone()), move |_, n| h.lock().unwrap().push(n.clone())).unwrap();
        assert_eq!(k.kept.wait(Duration::from_secs(60)), State::Ready);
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

/// The journal only answers for places where one of its records begins. If it doesn't for the one that was kept, everything is
/// read again, and only once.
#[cfg(windows)]
#[test]
fn a_place_that_the_journal_does_not_know() {
    let p = Place::new("no-answer");
    std::fs::write(p.root.join("a"), b"x").unwrap();
    let file = p.all.join("kept.idx");
    p.look_around();
    let begun = Arc::new(AtomicUsize::new(0));
    let start = || {
        let b = begun.clone();
        b.store(0, Relaxed);
        let tell = move |_: &seekore::watch::Kept, n: &News| {
            b.fetch_add(usize::from(matches!(n, News::State(State::Reading))), Relaxed);
        };
        Keeper::start(&p.root(), Options::default(), Some(file.clone()), tell).unwrap()
    };
    let k = start();
    assert_eq!(k.kept.wait(Duration::from_secs(60)), State::Ready);
    if k.kept.disk().about.journal.is_none() {
        return;
    }
    settled(&k.kept);
    drop(k);
    // Four bytes before it is still within the record before.
    let mut b = std::fs::read(&file).unwrap();
    let at = b.windows(7).position(|w| w == b"\"next\":").unwrap() + 7;
    let end = at + b[at..].iter().position(|c| !c.is_ascii_digit()).unwrap();
    let next = std::str::from_utf8(&b[at..end]).unwrap().parse::<i64>().unwrap() - 4;
    b.splice(at..end, next.to_string().into_bytes());
    std::fs::write(&file, b).unwrap();
    std::fs::write(p.root.join("b"), b"x").unwrap();
    let k = start();
    assert_eq!(k.kept.wait(Duration::from_secs(20)), State::Ready);
    agree(&k.kept, &p, &[]);
    assert!(k.kept.progress.entries.load(Relaxed) > 0, "it wasn't read again");
    assert_eq!(begun.load(Relaxed), 2);
}

/// On Windows, a folder can't be moved for the moment in which anybody has something in it open.
fn moved(from: &Path, to: &Path) {
    let start = Instant::now();
    while let Err(e) = std::fs::rename(from, to) {
        assert!(start.elapsed() < Duration::from_secs(20), "{from:?} can't be moved: {e}");
        std::thread::sleep(Duration::from_millis(10));
    }
}

/// The whole folder goes away and comes back, like a disk that is pulled out and put in again.
#[test]
fn gone_and_back() {
    let p = Place::new("back");
    let mut rng = random(3);
    (0..60).for_each(|_| drop(step(&p, &mut rng)));
    p.look_around();
    let k = Keeper::start(&p.root(), Options::default(), None, |_, _| {}).unwrap();
    for _ in 0..2 {
        assert_eq!(k.kept.wait(Duration::from_secs(60)), State::Ready);
        agree(&k.kept, &p, &[]);
        let n = k.kept.disk().count();
        let away = p.all.join("away");
        moved(&p.root, &away);
        let start = Instant::now();
        while !matches!(k.kept.state(), State::Away(_)) {
            assert!(start.elapsed() < Duration::from_secs(20), "it doesn't notice that the folder is gone: {:?}", k.kept.state());
            std::thread::sleep(Duration::from_millis(20));
        }
        println!("{}: missed after {} ms", k.kept.root, start.elapsed().as_millis());
        // What was there can still be found.
        assert_eq!(k.kept.disk().count(), n);
        moved(&away, &p.root);
        (0..5).for_each(|_| drop(step(&p, &mut rng)));
        let start = Instant::now();
        while k.kept.state() != State::Ready {
            assert!(start.elapsed() < Duration::from_secs(20), "it doesn't notice that the folder is back: {:?}", k.kept.state());
            std::thread::sleep(Duration::from_millis(20));
        }
        println!("{}: back after {} ms", k.kept.root, start.elapsed().as_millis());
        (0..20).for_each(|_| drop(step(&p, &mut rng)));
    }
}

/// A disk that is about to be taken out: nothing on it is open any more. Once it was away, it is watched again.
#[test]
fn let_go() {
    let p = Place::new("let-go");
    let f = |a: &str| std::fs::write(p.root.join(a), b"x").unwrap();
    f("1");
    let file = p.all.join("kept.idx");
    p.look_around();
    let k = Keeper::start(&p.root(), Options::default(), Some(file.clone()), |_, _| {}).unwrap();
    let names = || index(&k.kept.disk()).into_keys().map(|p| p[k.kept.root.len() + 1..].to_string()).collect::<Vec<_>>();
    let soon = |want: &[&str]| {
        let start = Instant::now();
        while k.kept.state() != State::Ready || names() != want {
            assert!(start.elapsed() < Duration::from_secs(20), "{:?} {:?} instead of {want:?}", k.kept.state(), names());
            std::thread::sleep(Duration::from_millis(20));
        }
    };
    soon(&["1"]);
    for (i, now) in [["1", "2", "3"].as_slice(), &["1", "2", "3", "4", "5"]].into_iter().enumerate() {
        assert!(k.kept.let_go(Duration::from_secs(20)));
        assert!(matches!(k.kept.state(), State::Away(_)) && file.exists());
        #[cfg(target_os = "linux")]
        {
            let open: Vec<_> = std::fs::read_dir("/proc/self/fd")
                .unwrap()
                .flatten()
                .filter_map(|e| std::fs::read_link(e.path()).ok())
                .filter(|l| l.starts_with(p.root()))
                .collect();
            assert!(open.is_empty(), "still open: {open:?}");
        }
        #[cfg(windows)]
        {
            use std::os::windows::fs::OpenOptionsExt;
            // For oneself alone (no sharing), which can't be had while anybody else has it open. A folder needs the second one.
            let alone = || std::fs::OpenOptions::new().read(true).share_mode(0).custom_flags(0x0200_0000).open(&p.root);
            // (Other programs look into new folders too, for a moment.)
            let free = (0..100).any(|_| {
                alone().is_ok() || {
                    std::thread::sleep(Duration::from_millis(20));
                    false
                }
            });
            assert!(free, "{:?}", alone());
        }
        f(&format!("{}", 2 * i + 2));
        std::thread::sleep(Duration::from_millis(1500));
        assert_eq!(names().len(), now.len() - 2, "nobody looks there now");
        if i == 0 {
            // Taken out and put in again.
            let away = p.all.join("away");
            moved(&p.root, &away);
            std::thread::sleep(Duration::from_millis(2500));
            moved(&away, &p.root);
        } else {
            // Somebody has changed their mind.
            k.kept.take_up();
        }
        f(&format!("{}", 2 * i + 3));
        soon(now);
    }
}

/// Nobody needs the list for a while: it isn't in memory, and is right again when somebody does. Without reading the disk again,
/// where the disk itself can tell what has changed; elsewhere the list stays.
#[test]
fn asleep() {
    let p = Place::new("asleep");
    let mut rng = random(21);
    (0..200).for_each(|_| drop(step(&p, &mut rng)));
    p.look_around();
    let file = p.all.join("kept.idx");
    let start = || Keeper::start(&p.root(), Options::default(), Some(file.clone()), |_, _| {}).unwrap();
    let k = start();
    assert_eq!(k.kept.wait(Duration::from_secs(60)), State::Ready);
    agree(&k.kept, &p, &[]);
    if k.kept.disk().about.journal.is_none() {
        k.kept.sleep();
        std::thread::sleep(Duration::from_millis(300));
        assert!(k.kept.state() == State::Ready && k.kept.disk().count() > 0);
        return;
    }
    let read = k.kept.progress.entries.load(Relaxed);
    let sleeps = |k: &Keeper| {
        let start = Instant::now();
        k.kept.sleep();
        while k.kept.state() != State::Asleep || k.kept.disk().count() > 1 {
            assert!(start.elapsed() < Duration::from_secs(20), "{:?}", k.kept.state());
            std::thread::sleep(Duration::from_millis(5));
        }
    };
    let many = index(&k.kept.disk()).len();
    for round in 0..6 {
        sleeps(&k);
        // What happens now is only heard of later.
        let what: Vec<String> = (0..rng.usize(..60)).map(|_| step(&p, &mut rng)).collect();
        assert!(k.kept.disk().count() == 1 && many > 5, "only the folder itself");
        if round == 3 {
            // The list isn't where it was: nobody else can tell what was there, so the disk is read again.
            std::fs::remove_file(&file).unwrap();
        }
        assert!(k.kept.wake(Duration::from_secs(20)));
        assert!(k.kept.disk().count() > 1 || round == 3, "the list is there as soon as it is awake");
        agree(&k.kept, &p, &what);
        assert_eq!(k.kept.progress.entries.load(Relaxed) != read, round >= 3, "round {round}");
    }
    // The program ends meanwhile, and nothing is lost.
    sleeps(&k);
    let what: Vec<String> = (0..20).map(|_| step(&p, &mut rng)).collect();
    drop(k);
    let k = start();
    assert_eq!(k.kept.wait(Duration::from_secs(60)), State::Ready);
    agree(&k.kept, &p, &what);
    assert_eq!(k.kept.progress.entries.load(Relaxed), 0, "it was read again");
    // It can be let go meanwhile, like any other.
    sleeps(&k);
    assert!(k.kept.let_go(Duration::from_secs(20)));
    assert!(k.kept.disk().count() > 1, "what was known of it can still be searched");
}

/// Somebody needs the list, and doesn't need it any more, again and again, in whatever moment.
#[test]
fn asleep_and_awake() {
    let p = Place::new("awake");
    let mut rng = random(22);
    (0..100).for_each(|_| drop(step(&p, &mut rng)));
    let k = Keeper::start(&p.root(), Options::default(), Some(p.all.join("kept.idx")), |_, _| {}).unwrap();
    assert_eq!(k.kept.wait(Duration::from_secs(60)), State::Ready);
    for round in 0..150 * more() {
        k.kept.sleep();
        let what: Vec<String> = (0..rng.usize(..4)).map(|_| step(&p, &mut rng)).collect();
        std::thread::sleep(Duration::from_micros(rng.u64(..4000)));
        assert!(k.kept.wake(Duration::from_secs(20)));
        assert!(k.kept.disk().count() > 1);
        if round % 10 == 0 {
            agree(&k.kept, &p, &what);
        }
    }
    agree(&k.kept, &p, &[]);
}

/// A program that fails at what it does with the news doesn't leave an index behind that is never up to date again.
#[test]
fn a_mistake_in_the_program() {
    let p = Place::new("mistake");
    std::fs::write(p.root.join("a"), "1").unwrap();
    let times = Arc::new(AtomicUsize::new(0));
    let t = times.clone();
    let tell = move |_: &seekore::watch::Kept, n: &News| {
        if matches!(n, News::Changed(_)) && t.fetch_add(1, Relaxed) < 2 {
            panic!("a mistake");
        }
    };
    let k = Keeper::start(&p.root(), Options::default(), None, tell).unwrap();
    assert_eq!(k.kept.wait(Duration::from_secs(60)), State::Ready);
    // What changes while everything is read again is only in what was read, so this can take some rounds.
    for i in 0.. {
        assert!(i < 20, "nothing is told any more: {:?}", k.kept.state());
        std::fs::write(p.root.join("a"), vec![b'x'; i + 2]).unwrap();
        std::fs::write(p.root.join(format!("b{i}")), "2").unwrap();
        agree(&k.kept, &p, &[format!("round {i}")]);
        settled(&k.kept);
        if times.load(Relaxed) > 2 && k.kept.state() == State::Ready {
            break;
        }
    }
}

/// Waits until everything that has happened so far is told, too: the index is right a moment before.
fn settled(k: &seekore::watch::Kept) {
    let (start, idle) = (Instant::now(), k.idle());
    while k.idle() == idle && start.elapsed() < Duration::from_secs(20) {
        std::thread::sleep(Duration::from_millis(10));
    }
}

/// Many disks give the number of a deleted file to the next new one, but most of them can tell the two apart.
#[test]
fn the_same_number() {
    let p = Place::new("same");
    let (a, b) = (p.root.join("a"), p.root.join("b"));
    let number = |f: &Path| seekore::sys::number_of(&f.to_string_lossy());
    std::fs::write(&a, "1").unwrap();
    let Some(old) = number(&a) else { return println!("there are no numbers here that last") };
    std::fs::rename(&a, &b).unwrap();
    assert_eq!(number(&b).as_ref(), Some(&old), "it is the same file at another place");
    assert_eq!(old.to_string().parse(), Ok(old.clone()));
    assert_eq!(old.is(&old), old.turn().map(|_| true));
    let mut again = 0;
    for _ in 0..50 {
        std::fs::remove_file(&b).unwrap();
        std::fs::write(&b, "2").unwrap();
        let new = number(&b).unwrap();
        if new.file as u32 == old.file as u32 {
            assert_eq!(new.is(&old), old.turn().map(|_| false), "{new} and {old}");
            again += 1;
        }
    }
    println!("{old} was used again {again} times; the disk can tell: {}", old.turn().is_some());
    if cfg!(target_os = "linux") {
        assert!(old.turn().is_some(), "all disks with such numbers can tell it, as far as is known");
    }
}

/// Linux says from where to where something was moved, whatever numbers the files have.
#[cfg(any(target_os = "linux", target_os = "android"))]
#[test]
fn where_it_went() {
    let p = Place::new("went");
    let at = |n: &str| p.root.join(n);
    std::fs::write(at("a"), "one").unwrap();
    std::fs::write(at("b"), "three").unwrap();
    // The moves, and the entries of files that were changed.
    let told: Arc<Mutex<(Vec<(u32, u32)>, Vec<u32>)>> = Default::default();
    let t = told.clone();
    let tell = move |_: &seekore::watch::Kept, n: &News| {
        if let News::Changed(c) = n {
            let mut t = t.lock().unwrap();
            t.0.extend(&c.moved);
            t.1.extend(c.other.iter().chain(&c.written));
        }
    };
    let k = Keeper::start(&p.root(), Options::default(), None, tell).unwrap();
    assert_eq!(k.kept.wait(Duration::from_secs(60)), State::Ready);
    let entry = |n: &str| k.kept.disk().at_path(&format!("{}/{n}", p.root())).unwrap();
    for round in 0..8 {
        let (a, b) = (entry("a"), entry("b"));
        moved(&at("a"), &at("between"));
        moved(&at("b"), &at("a"));
        moved(&at("between"), &at("b"));
        agree(&k.kept, &p, &["they have changed places".into()]);
        settled(&k.kept);
        let end = |mut e: u32| {
            told.lock().unwrap().0.iter().for_each(|m| e = if m.0 == e { m.1 } else { e });
            e
        };
        assert_eq!((end(a), end(b)), (entry("b"), entry("a")), "round {round}: {:?}", told.lock().unwrap());
        // This is another file, and nobody must take it for the old one. (Of another size, so that `agree` sees when it is
        // in the index.)
        let b = entry("b");
        told.lock().unwrap().1.clear();
        std::fs::remove_file(at("b")).unwrap();
        std::fs::write(at("b"), "x".repeat(6 + round)).unwrap();
        moved(&at("b"), &at("c"));
        moved(&at("c"), &at("b"));
        agree(&k.kept, &p, &["one is new".into()]);
        settled(&k.kept);
        // Unless it was seen in the place of the old one before it was moved: then that one has changed, as far as anybody can
        // tell. On Android's shared storage it is like that.
        assert!(end(b) == b || told.lock().unwrap().1.contains(&b), "round {round}, {b}: {:?}", told.lock().unwrap());
    }
}

/// Windows gives the number of a file that was deleted to the next new one, and that one may say nothing about itself. The old
/// one is gone all the same.
#[cfg(windows)]
#[test]
fn its_number_goes_to_another() {
    let p = Place::new("number");
    let closed = p.out.join("closed");
    std::fs::create_dir_all(&closed).unwrap();
    let acl = |what: &[&str]| assert!(std::process::Command::new("icacls").arg(&closed).args(what).output().unwrap().status.success());
    // Nobody can list this folder, or see what is in it.
    acl(&["/deny", "*S-1-1-0:(OI)(CI)(RD,RA)"]);
    p.look_around();
    let k = Keeper::start(&p.root(), Options::default(), None, |_, _| {}).unwrap();
    assert_eq!(k.kept.wait(Duration::from_secs(60)), State::Ready);
    let (mut old, mut new) = (std::collections::HashSet::new(), vec![]);
    let number = |f: &Path| seekore::sys::number_of(&f.to_string_lossy()).and_then(|n| seekore::sys::short(&n));
    for round in 0..10 {
        let mine: Vec<_> = (0..20).map(|i| p.root.join(format!("{round} {i}"))).collect();
        mine.iter().for_each(|f| std::fs::write(f, "x").unwrap());
        agree(&k.kept, &p, &["written".into()]);
        old.extend(mine.iter().filter_map(|f| number(f)));
        for f in &mine {
            std::fs::remove_file(f).unwrap();
            new.push(closed.join(f.file_name().unwrap()));
            std::fs::write(new.last().unwrap(), "y").unwrap();
        }
        agree(&k.kept, &p, &["deleted, and its number given away".into()]);
    }
    acl(&["/remove:d", "*S-1-1-0", "/t"]);
    println!("{} of {} numbers were used again", new.iter().filter_map(|f| number(f)).filter(|n| old.contains(n)).count(), old.len());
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
    p.look_around();
    let k = Keeper::start(&p.root(), Options { skip, ..Default::default() }, None, |_, _| {}).unwrap();
    assert_eq!(k.kept.wait(Duration::from_secs(60)), State::Ready);
    let now = |want: &[&str]| {
        let start = Instant::now();
        loop {
            let i: Vec<String> = index(&k.kept.disk()).into_keys().map(|p| p[k.kept.root.len() + 1..].to_string()).collect();
            if i == want {
                break;
            }
            assert!(start.elapsed() < Duration::from_secs(30), "{i:?} instead of {want:?}");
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
