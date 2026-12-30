//! The index against a plain list of paths, through thousands of random changes.

use seekore::build::{Batch, Numbers, build};
use seekore::disk::{About, Disk, Meta, NONE, attr};
use seekore::live::Changed;
use std::collections::BTreeMap;

type Plain = BTreeMap<String, Meta>;

fn name(rng: &mut fastrand::Rng) -> String {
    let words =
        ["a", "B", "Readme", "readme", "README", "img1", "img10", "img2", "Café", "cafe", "x.png", "Ünï.TXT", "日本", "one two", ".hidden", "z9", "z09"];
    match rng.u8(..4) {
        0 => format!("{}{}", rng.choice(words).unwrap(), rng.u32(..5)),
        _ => rng.choice(words).unwrap().to_string(),
    }
}

fn meta(rng: &mut fastrand::Rng, folder: bool) -> Meta {
    let size = match rng.u8(..10) {
        0 => rng.u64(..1 << 40),
        1 => u32::MAX as u64,
        _ => rng.u64(..100_000),
    };
    Meta {
        size: if folder { 0 } else { size },
        time: rng.u32(1..2_000_000_000),
        made: rng.u32(1..2_000_000_000),
        attr: u16::from(folder) | rng.u16(..8) << 1,
        id: rng.u32(1..500),
    }
}

/// Everything that the index says, against the list.
fn check(d: &Disk, p: &Plain, root: &str, what: &str) {
    let there: Vec<u32> = (0..d.len() as u32).filter(|e| d.is_there(*e)).collect();
    let mut paths: Vec<String> = there.iter().map(|e| d.path(*e)).collect();
    paths.sort();
    let mut want: Vec<String> = p.keys().cloned().chain([root.to_string()]).collect();
    want.sort();
    assert_eq!(paths, want, "{what}");
    assert_eq!(d.count(), want.len(), "{what}");
    for e in &there {
        let path = d.path(*e);
        let below = |q: &str| q.strip_prefix(path.trim_end_matches('/')).and_then(|r| r.strip_prefix('/')).map(str::to_string);
        assert_eq!(d.find_path(&path), Some(*e), "{what}: {path}");
        if path == root {
            assert_eq!(d.size(*e), p.values().map(|m| m.size).sum::<u64>(), "{what}");
            continue;
        }
        let m = p[&path];
        let got = d.meta(*e);
        assert_eq!((got.time, got.made, got.attr, got.id), (m.time, m.made, m.attr, m.id), "{what}: {path}");
        if m.attr & attr::FOLDER == 0 {
            assert_eq!(got.size, m.size, "{what}: {path}");
        } else {
            assert_eq!(got.size, p.iter().filter(|(q, _)| below(q).is_some()).map(|(_, m)| m.size).sum::<u64>(), "{what}: {path}");
            let mut kids: Vec<String> = d.kids(*e).iter().map(|k| d.name(*k).into_owned()).collect();
            kids.sort();
            let mut want: Vec<String> = p.keys().filter_map(|q| below(q)).filter(|r| !r.contains('/')).collect();
            want.sort();
            assert_eq!(kids, want, "{what}: {path}");
        }
        assert!(d.by_id(m.id).contains(e), "{what}: {path}");
    }
}

fn random(seed: u64, root: &str, numbers: Numbers, steps: usize) {
    let mut rng = fastrand::Rng::with_seed(seed);
    let about = About { root: root.into(), ..Default::default() };
    let slash = if root.ends_with('/') { "" } else { "/" };
    // Built from batches in a random order.
    let mut p = Plain::new();
    let mut folders: Vec<(String, u32)> = vec![(format!("{root}{slash}"), 5)];
    let mut batches: Vec<Batch> = (0..4).map(|_| Batch::default()).collect();
    for n in 0..rng.usize(..200) {
        let (at, key) = rng.choice(&folders).unwrap().clone();
        let folder = rng.u8(..3) == 0;
        let (x, m) = (name(&mut rng), meta(&mut rng, folder));
        let path = format!("{at}{x}");
        if p.contains_key(&path) {
            continue;
        }
        let own = if folder { 100 + n as u32 } else { NONE };
        rng.choice(&mut batches).unwrap().push(key, own, x.as_bytes(), m);
        if folder {
            folders.push((format!("{path}/"), own));
        }
        p.insert(path, m);
    }
    rng.shuffle(&mut batches);
    let mut d = build(about, 5, Meta { attr: attr::FOLDER, ..Default::default() }, numbers, batches);
    let what = format!("seed {seed}, {root}");
    check(&d, &p, root, &format!("{what}, built"));

    for step in 0..steps {
        let mut out = Changed::default();
        let some = |rng: &mut fastrand::Rng, p: &Plain, folder: bool| -> Option<String> {
            rng.choice(p.iter().filter(|x| !folder || x.1.attr & 1 == 1).map(|x| x.0.clone()).collect::<Vec<_>>())
        };
        let act = rng.u8(..10);
        let before = d.count();
        match act {
            // Something new, or something else under a name that is there.
            0..=4 => {
                let at = if rng.bool() { some(&mut rng, &p, true).map(|x| x + "/") } else { None }.unwrap_or(format!("{root}{slash}"));
                let folder = rng.u8(..3) == 0;
                let (x, m) = (name(&mut rng), meta(&mut rng, folder));
                let path = format!("{at}{x}");
                let at = d.find_path(&at).unwrap();
                let was = p.get(&path).copied();
                d.put(at, x.as_bytes(), m, &mut out).unwrap();
                if let Some(w) = was {
                    // What has another number is something else, and what was in it is gone. Only on Windows disks without
                    // lasting numbers it says nothing, and files get another one whenever they are written anew.
                    let other = match numbers {
                        Numbers::Records => w.id != m.id,
                        _ => cfg!(unix) && folder && w.id != m.id,
                    };
                    if other || w.attr & 1 != m.attr & 1 {
                        p.retain(|q, _| !q.starts_with(&format!("{path}/")));
                    }
                }
                p.insert(path, m);
            }
            5 | 6 => {
                if let Some(x) = some(&mut rng, &p, false) {
                    d.remove(d.find_path(&x).unwrap(), &mut out);
                    p.retain(|q, _| *q != x && !q.starts_with(&format!("{x}/")));
                }
            }
            7 | 8 => {
                let folder = rng.bool();
                if let Some(x) = some(&mut rng, &p, folder) {
                    let at = if rng.bool() { some(&mut rng, &p, true).map(|x| x + "/") } else { None }.unwrap_or(format!("{root}{slash}"));
                    let n = name(&mut rng);
                    let to = format!("{at}{n}");
                    let into_itself = at.starts_with(&format!("{x}/"));
                    // No disk lets a folder take the place of one that it is in.
                    if x.starts_with(&format!("{to}/")) {
                        continue;
                    }
                    let got = d.rename(d.find_path(&x).unwrap(), d.find_path(&at).unwrap(), n.as_bytes(), &mut out);
                    assert_eq!(got.is_none(), into_itself, "{what}: {x} to {to}");
                    if !into_itself && to != x {
                        p.retain(|q, _| *q != to && !q.starts_with(&format!("{to}/")));
                        let moved: Vec<(String, Meta)> = p
                            .iter()
                            .filter(|(q, _)| **q == x || q.starts_with(&format!("{x}/")))
                            .map(|(q, m)| (format!("{to}{}", &q[x.len()..]), *m))
                            .collect();
                        p.retain(|q, _| *q != x && !q.starts_with(&format!("{x}/")));
                        p.extend(moved);
                    }
                }
            }
            _ => {
                let stamp = d.stamp;
                d = d.tidy().0;
                if rng.u8(..4) == 0 {
                    // Through a file and back.
                    let f = std::env::temp_dir().join(format!("seekore-{}-{seed}.idx", std::process::id()));
                    d.save(&f).unwrap();
                    d = Disk::load(&f).unwrap();
                    let whole = std::fs::read(&f).unwrap();
                    let mut bad = whole.clone();
                    let i = rng.usize(..bad.len());
                    bad[i] ^= 1 << rng.u8(..8);
                    std::fs::write(&f, &bad).unwrap();
                    // A change in the text of the first line can go unnoticed, if it is still good JSON.
                    assert!(i < 6000 || Disk::load(&f).is_err(), "{what}: byte {i} of {}", bad.len());
                    std::fs::write(&f, &whole[..i]).unwrap();
                    assert!(Disk::load(&f).is_err());
                    std::fs::remove_file(&f).unwrap();
                }
                assert!(d.stamp != stamp && d.untidy() == d.about.root.matches('/').count().saturating_sub(usize::from(d.about.root.ends_with('/'))));
            }
        }
        assert_eq!(d.count(), before + out.came.len() - out.went.len(), "{what}, step {step}");
        check(&d, &p, root, &format!("{what}, step {step}, act {act}"));
    }
}

#[test]
fn against_a_list() {
    let more: u64 = std::env::var("MORE").ok().and_then(|m| m.parse().ok()).unwrap_or(1);
    let t: Vec<_> = (0..8u64)
        .map(|k| {
            std::thread::spawn(move || {
                for s in 0..12 * more {
                    let root = ["C:/", "/", "C:/Work/Umodo", "/storage/emulated/0"][(s % 4) as usize];
                    random(k * 1000 + s, root, if s % 3 == 0 { Numbers::Records } else { Numbers::Any }, 40);
                }
            })
        })
        .collect();
    t.into_iter().for_each(|t| t.join().unwrap());
}
