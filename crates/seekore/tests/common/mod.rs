//! What the tests with changing files have in common.
#![allow(dead_code)]

use seekore::disk::{Disk, attr};
use seekore::watch::Kept;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

pub type Said = BTreeMap<String, (u64, u32, u16)>;

/// Hidden, system and so on: not what NTFS does on its own.
pub const SEEN: u16 = attr::FOLDER | attr::HIDDEN | attr::READ_ONLY | attr::LINK;

pub fn index(d: &Disk) -> Said {
    (0..d.len() as u32)
        .filter(|e| d.is_there(*e) && *e != d.root())
        .map(|e| {
            (d.path(e), {
                let m = d.meta(e);
                (if d.is_folder(e) { 0 } else { m.size }, if d.is_folder(e) { 0 } else { m.time }, m.attr & SEEN)
            })
        })
        .collect()
}

/// What is really there, asked in another way than the index does.
pub fn disk(root: &Path) -> Said {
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

pub struct Place {
    pub all: PathBuf,
    pub root: PathBuf,
    /// Beside the root, where the index doesn't look.
    pub out: PathBuf,
    /// The path of the root as the system says it.
    pub real: String,
}

impl Place {
    pub fn new(name: &str) -> Place {
        let dir = std::env::var("LIVE_DIR").map(PathBuf::from).unwrap_or_else(|_| std::env::temp_dir());
        let all = dir.join(format!("seekore-live-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&all);
        std::fs::create_dir_all(all.join("root")).unwrap();
        std::fs::create_dir_all(all.join("out")).unwrap();
        let real = std::fs::canonicalize(all.join("root")).unwrap().to_string_lossy().replace('\\', "/").trim_start_matches("//?/").to_string();
        assert!(real.ends_with("/root"), "{real}");
        Place { root: all.join("root"), out: all.join("out"), all, real }
    }
    pub fn root(&self) -> String {
        self.real.clone()
    }

    /// Opens every file by each of its names. On Windows a folder only learns so that a file was changed by another name,
    /// and that name may be outside by now: nobody could know then, who only reads the folders.
    pub fn look_around(&self) {
        #[cfg(windows)]
        all(&self.root, false).iter().for_each(|f| drop(std::fs::File::open(f)));
    }
}

impl Drop for Place {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.all);
    }
}

pub const NAMES: &[&str] = &[
    "a",
    "b",
    "c",
    "Work",
    "work.txt",
    "Café",
    "日本語",
    "one two",
    ".hidden",
    "x.png",
    "y.PNG",
    "long name with many letters and spaces.tar.gz",
    "d1",
    "d2",
    "d3",
];

pub fn all(dir: &Path, folders: bool) -> Vec<PathBuf> {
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

/// Linux reports a change only for the name through which it was made. If that name is gone again before anybody could look at
/// it, nobody can know that the other names of the file have changed.
#[cfg(unix)]
fn let_look(p: &Path) {
    use std::os::unix::fs::MetadataExt;
    if std::fs::symlink_metadata(p).is_ok_and(|m| m.is_file() && m.nlink() > 1) {
        std::thread::sleep(Duration::from_millis(400));
    }
}

#[cfg(not(unix))]
fn let_look(_: &Path) {}

/// Does something with the files. What the disk refuses isn't done.
pub fn step(p: &Place, rng: &mut fastrand::Rng) -> String {
    use std::fs::*;
    let mut dirs = all(&p.root, true);
    dirs.push(p.root.clone());
    let files = all(&p.root, false);
    let dir = rng.choice(&dirs).unwrap().clone();
    let name = |rng: &mut fastrand::Rng| {
        if rng.u8(..3) == 0 { format!("{}{}", rng.choice(NAMES).unwrap(), rng.u8(..30)) } else { rng.choice(NAMES).unwrap().to_string() }
    };
    let to = dir.join(name(rng));
    let any = |rng: &mut fastrand::Rng, folders: bool| rng.choice(if folders { &dirs[..dirs.len() - 1] } else { &files }).cloned();
    let some = vec![7u8; rng.usize(..5000)];
    match rng.u8(..30) {
        0..=7 => {
            let _ = write(&to, &some);
            let_look(&to);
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
                let_look(&f);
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
                let_look(&to);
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

/// Waits until index and disk say the same. How long that took. On a computer with much to do, it can take long until all
/// reports were read; but after that the index has to be right soon.
pub fn agree(k: &Kept, p: &Place, what: &[String]) -> Duration {
    let (start, idle) = (Instant::now(), k.idle());
    let fuse = k.disk().about.system.starts_with("fuse");
    let mut read = None;
    loop {
        let (i, d) = (index(&k.disk()), disk(&p.root));
        // Paths of the disk begin as the test was given them.
        let d: Said = d.into_iter().map(|(x, y)| (format!("{}{}", k.root, &x[p.root.to_string_lossy().len()..]), y)).collect();
        if same(&i, &d, fuse) && numbers(&k.disk()) {
            let t = start.elapsed();
            if t > Duration::from_secs(1) {
                println!("{}: {} files took {} ms", k.root, i.len(), t.as_millis());
            }
            check(&k.disk());
            return t;
        }
        if k.idle() > idle {
            read.get_or_insert_with(Instant::now);
        }
        if read.is_some_and(|t| t.elapsed() > Duration::from_secs(12)) || start.elapsed() > Duration::from_secs(200) {
            let more: Vec<_> = i.iter().filter(|(p, m)| d.get(*p) != Some(m)).take(8).collect();
            let less: Vec<_> = d.iter().filter(|(p, m)| i.get(*p) != Some(m)).take(8).collect();
            panic!(
                "{} {} index {} disk {} state {:?}, all was read after {:?} ms\nonly in the index: {more:#?}\nonly on the disk: {less:#?}\nafter:\n{}",
                p.real,
                k.root,
                i.len(),
                d.len(),
                k.state(),
                read.map(|t| (t - start).as_millis()),
                what.join("\n")
            );
        }
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// Android's shared storage first says when the program has written a file, and some time later, when nobody asks, when the
/// disk behind it has: that can be the next second.
fn same(i: &Said, d: &Said, fuse: bool) -> bool {
    i == d || fuse && i.len() == d.len() && i.iter().zip(d).all(|((p, a), (q, b))| (p, a.0, a.2) == (q, b.0, b.2) && a.1.abs_diff(b.1) <= 1)
}

/// The index knows the files by the right numbers.
pub fn numbers(d: &Disk) -> bool {
    use seekore::sys::{Look, look};
    !cfg!(unix) || (0..d.len() as u32).filter(|e| d.is_there(*e)).all(|e| matches!(look(d.path(e).as_bytes()), Look::There(m) if d.meta(e).id == m.id))
}

/// The sums that the index keeps are right.
pub fn check(d: &Disk) {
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

pub fn more() -> usize {
    std::env::var("MORE").ok().and_then(|m| m.parse().ok()).unwrap_or(1)
}

/// Random numbers, others for each `n` and for each `SEED` from outside.
pub fn random(n: u64) -> fastrand::Rng {
    let seed: u64 = std::env::var("SEED").ok().and_then(|m| m.parse().ok()).unwrap_or(0);
    fastrand::Rng::with_seed(n + 1000 * seed + 100 * more() as u64)
}
