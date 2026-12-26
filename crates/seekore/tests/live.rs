//! Files come, change, move and go, and a moment later the index has to say the same as the disk.
//!
//! `LIVE_DIR` is where this happens (the folder for temporary files if it isn't given), `MORE` how many times as much of it.

use seekore::disk::{Disk, attr};
use seekore::scan::Options;
use seekore::watch::{Keeper, News, State};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

type Said = BTreeMap<String, (u64, u32, u16)>;

/// Hidden, system and so on: not what NTFS does on its own.
const SEEN: u16 = attr::FOLDER | attr::HIDDEN | attr::READ_ONLY | attr::LINK;

fn index(d: &Disk) -> Said {
    (0..d.len() as u32).filter(|e| d.is_there(*e) && *e != d.root()).map(|e| (d.path(e), { let m = d.meta(e); (if d.is_folder(e) { 0 } else { m.size }, if d.is_folder(e) { 0 } else { m.time }, m.attr & SEEN) })).collect()
}

/// What is really there, asked in another way than the index does.
fn disk(root: &Path) -> Said {
    fn go(p: &Path, out: &mut Said) {
        for e in std::fs::read_dir(p).into_iter().flatten().flatten() {
            let Ok(m) = std::fs::symlink_metadata(e.path()) else { continue };
            let name = e.file_name().to_string_lossy().into_owned();
            let time = m.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map_or(0, |d| d.as_secs() as u32);
            let mut a = 0;
            #[cfg(windows)]
            {
                use std::os::windows::fs::MetadataExt;
                a |= u16::from(m.file_attributes() & 2 != 0) * attr::HIDDEN;
            }
            #[cfg(not(windows))]
            {
                a |= u16::from(name.starts_with('.')) * attr::HIDDEN;
            }
            let _ = &name;
            a |= u16::from(m.permissions().readonly()) * attr::READ_ONLY;
            if m.is_symlink() {
                a = a & !attr::READ_ONLY | attr::LINK;
            }
            a |= u16::from(m.is_dir()) * attr::FOLDER;
            out.insert(e.path().to_string_lossy().replace('\\', "/"), if m.is_dir() { (0, 0, a) } else { (m.len(), time, a) });
            if m.is_dir() {
                go(&e.path(), out);
            }
        }
    }
    let mut out = Said::new();
    go(root, &mut out);
    out
}

struct Place {
    all: PathBuf,
    root: PathBuf,
    /// Beside the root, where the index doesn't look.
    out: PathBuf,
    /// The path of the root as the system says it.
    real: String,
}

impl Place {
    fn new(name: &str) -> Place {
        let dir = std::env::var("LIVE_DIR").map(PathBuf::from).unwrap_or_else(|_| std::env::temp_dir());
        let all = dir.join(format!("seekore-live-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&all);
        std::fs::create_dir_all(all.join("root")).unwrap();
        std::fs::create_dir_all(all.join("out")).unwrap();
        let real = std::fs::canonicalize(all.join("root")).unwrap().to_string_lossy().replace('\\', "/").trim_start_matches("//?/").to_string();
        assert!(real.ends_with("/root"), "{real}");
        Place { root: all.join("root"), out: all.join("out"), all, real }
    }
    fn root(&self) -> String {
        self.real.clone()
    }
}

impl Drop for Place {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.all);
    }
}

const NAMES: &[&str] = &["a", "b", "c", "Work", "work.txt", "Café", "日本語", "one two", ".hidden", "x.png", "y.PNG", "long name with many letters and spaces.tar.gz", "d1", "d2", "d3"];

fn all(dir: &Path, folders: bool) -> Vec<PathBuf> {
    let mut out = vec![];
    let mut open = vec![dir.to_path_buf()];
    while let Some(d) = open.pop() {
        for e in std::fs::read_dir(&d).into_iter().flatten().flatten() {
            let is = e.file_type().is_ok_and(|t| t.is_dir());
            if is {
                open.push(e.path());
            }
            if is == folders {
                out.push(e.path());
            }
        }
    }
    out.sort();
    out
}

/// Does something with the files. What the disk refuses isn't done.
fn step(p: &Place, rng: &mut fastrand::Rng) -> String {
    use std::fs::*;
    let mut dirs = all(&p.root, true);
    dirs.push(p.root.clone());
    let files = all(&p.root, false);
    let dir = rng.choice(&dirs).unwrap().clone();
    let name = |rng: &mut fastrand::Rng| if rng.u8(..3) == 0 { format!("{}{}", rng.choice(NAMES).unwrap(), rng.u8(..30)) } else { rng.choice(NAMES).unwrap().to_string() };
    let to = dir.join(name(rng));
    let any = |rng: &mut fastrand::Rng, folders: bool| rng.choice(if folders { &dirs[..dirs.len() - 1] } else { &files }).cloned();
    let some = vec![7u8; rng.usize(..5000)];
    match rng.u8(..30) {
        0..=7 => {
            let _ = write(&to, &some);
            format!("write {to:?}")
        }
        8..=11 => {
            let _ = create_dir(&to);
            format!("mkdir {to:?}")
        }
        12 => {
            let deep = to.join(name(rng)).join(name(rng));
            let _ = create_dir_all(&deep);
            let _ = write(deep.join("in the deep"), &some);
            format!("mkdirs {deep:?}")
        }
        13..=15 => match any(rng, false) {
            Some(f) => {
                let _ = rename(&f, &to);
                format!("move {f:?} to {to:?}")
            }
            None => String::new(),
        },
        16..=18 => match any(rng, true) {
            Some(f) => {
                let _ = rename(&f, &to);
                format!("move {f:?} to {to:?}")
            }
            None => String::new(),
        },
        19 | 20 => match any(rng, false) {
            Some(f) => {
                let _ = remove_file(&f);
                format!("remove {f:?}")
            }
            None => String::new(),
        },
        21 => match any(rng, true) {
            Some(f) => {
                let _ = remove_dir_all(&f);
                format!("remove {f:?} and all below")
            }
            None => String::new(),
        },
        22 => match any(rng, false) {
            Some(f) => {
                use std::io::Write;
                let _ = OpenOptions::new().append(true).open(&f).and_then(|mut f| f.write_all(&some));
                format!("append to {f:?}")
            }
            None => String::new(),
        },
        // Out of the indexed folder, and in again.
        23 => match any(rng, true) {
            Some(f) => {
                let to = p.out.join(format!("o{}", rng.u32(..)));
                let _ = rename(&f, &to);
                format!("out {f:?} to {to:?}")
            }
            None => String::new(),
        },
        24 | 25 => match rng.choice(&read_dir(&p.out).unwrap().flatten().map(|e| e.path()).collect::<Vec<_>>()) {
            Some(f) => {
                let _ = rename(f, &to);
                format!("in {f:?} to {to:?}")
            }
            None => String::new(),
        },
        // Another name for the same file.
        26 => match any(rng, false) {
            Some(f) => {
                let _ = hard_link(&f, &to);
                // Linux reports a change only for the name through which it was made. If that name is new and gone again
                // before anybody could look at it, nobody can know that the other names have changed.
                #[cfg(unix)]
                std::thread::sleep(Duration::from_millis(150));
                format!("link {to:?} to {f:?}")
            }
            None => String::new(),
        },
        27 => match any(rng, false) {
            Some(f) => {
                let ro = rng.bool();
                if let Ok(m) = metadata(&f) {
                    let mut q = m.permissions();
                    q.set_readonly(ro);
                    // Read-only files can't be removed on Windows, so only for a moment.
                    let _ = set_permissions(&f, q.clone());
                    #[allow(clippy::permissions_set_readonly_false)]
                    q.set_readonly(false);
                    let _ = set_permissions(&f, q);
                }
                format!("permissions of {f:?}")
            }
            None => String::new(),
        },
        // As programs save: beside, and then over the old one.
        28 => match any(rng, false) {
            Some(f) => {
                let t = f.with_extension("tmp");
                let _ = write(&t, &some).and_then(|_| rename(&t, &f));
                format!("save {f:?}")
            }
            None => String::new(),
        },
        // Only other capitals.
        _ => match any(rng, rng.clone().bool()) {
            Some(f) => {
                let n = f.file_name().unwrap().to_string_lossy().into_owned();
                let n = if n.to_uppercase() == n { n.to_lowercase() } else { n.to_uppercase() };
                let _ = rename(&f, f.with_file_name(&n));
                format!("capitals of {f:?}")
            }
            None => String::new(),
        },
    }
}

/// Waits until index and disk say the same. How long that took.
fn agree(k: &Keeper, p: &Place, what: &[String]) -> Duration {
    let start = Instant::now();
    loop {
        let (i, d) = (index(&k.kept.disk()), disk(&p.root));
        // Paths of the disk begin as the test was given them.
        let d: Said = d.into_iter().map(|(x, y)| (format!("{}{}", k.kept.root, &x[p.root.to_string_lossy().len()..]), y)).collect();
        if i == d && numbers(&k.kept.disk()) {
            let t = start.elapsed();
            if t > Duration::from_secs(1) {
                println!("{}: {} files took {} ms", k.kept.root, i.len(), t.as_millis());
            }
            check(&k.kept.disk());
            return t;
        }
        if start.elapsed() > Duration::from_secs(12) {
            let more: Vec<_> = i.iter().filter(|(p, m)| d.get(*p) != Some(m)).take(8).collect();
            let less: Vec<_> = d.iter().filter(|(p, m)| i.get(*p) != Some(m)).take(8).collect();
            panic!("{} {} index {} disk {} state {:?}\nonly in the index: {more:#?}\nonly on the disk: {less:#?}\nafter:\n{}", p.real, k.kept.root, i.len(), d.len(), k.kept.state(), what.join("\n"));
        }
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// The index knows the files by the right numbers.
fn numbers(d: &Disk) -> bool {
    use seekore::sys::{Look, look};
    !cfg!(unix) || (0..d.len() as u32).filter(|e| d.is_there(*e)).all(|e| matches!(look(d.path(e).as_bytes()), Look::There(m) if d.meta(e).id == m.id))
}

/// The sums that the index keeps are right.
fn check(d: &Disk) {
    let mut size: BTreeMap<u32, (u64, usize)> = BTreeMap::new();
    for e in (0..d.len() as u32).filter(|e| d.is_there(*e)) {
        if let Some(p) = d.parent(e) {
            size.entry(p).or_default().1 += 1;
        }
        if !d.is_folder(e) {
            let mut at = d.parent(e);
            while let Some(p) = at {
                size.entry(p).or_default().0 += d.size(e);
                at = d.parent(p);
            }
        }
    }
    for e in (0..d.len() as u32).filter(|e| d.is_there(*e) && d.is_folder(*e)) {
        assert_eq!((d.size(e), d.kids(e).len()), size.get(&e).copied().unwrap_or_default(), "{}", d.path(e));
    }
}

fn more() -> usize {
    std::env::var("MORE").ok().and_then(|m| m.parse().ok()).unwrap_or(1)
}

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
                    times.push(agree(&k, &p, &what).as_millis());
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
        agree(&k, &p, &[format!("round {round}")]);
        if round > 0 {
            assert!(matches!(how.lock().unwrap()[0], News::Again), "what was kept is there at once");
            #[cfg(windows)]
            if k.kept.disk().about.system == "NTFS" {
                assert_eq!(k.kept.progress.entries.load(Relaxed), 0, "it was read again, though the journal knows what has changed");
            }
        }
        let what: Vec<String> = (0..20).map(|_| step(&p, &mut rng)).collect();
        agree(&k, &p, &what);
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
        agree(&k, &p, &[]);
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
