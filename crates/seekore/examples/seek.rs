//! Tries seekore out: `seek <what> …`, see the end of this file.

use seekore::disk::Disk;
use seekore::find::OnlyFiles;
use seekore::found::{By, Sort, search};
use seekore::plan::Plan;
use seekore::scan::{Options, Progress, scan};
use std::time::Instant;
use umodo_formats::time::Now;

fn ms(t: Instant) -> f64 {
    (t.elapsed().as_secs_f64() * 10_000.0).round() / 10.0
}

fn mb(b: u64) -> f64 {
    (b as f64 / 104_857.6).round() / 10.0
}

fn say(d: &Disk) {
    println!(
        "{} ({}, read as {}): {} entries, {} folders, {} closed; {} MB in memory, {} bytes per entry",
        d.about.root,
        d.about.system,
        d.about.how,
        d.count(),
        d.folders(),
        d.about.closed,
        mb(d.memory() as u64),
        d.memory() / d.count().max(1)
    );
}

fn read(root: &str, o: &Options) -> Disk {
    let t = Instant::now();
    let d = scan(root, o, &Progress::default()).unwrap_or_else(|e| panic!("{e}"));
    println!("{} ms", ms(t));
    say(&d);
    d
}

fn find(disks: &[&Disk], text: &str, show: usize) -> usize {
    let now = Now::here();
    let mut best = f64::MAX;
    let mut out = vec![];
    let mut total = 0;
    for _ in 0..5 {
        let t = Instant::now();
        let f = search(disks, &Plan::read(text, &now), Sort { by: By::Name, ..Default::default() }, &OnlyFiles, None);
        out = f.rows(disks, 0..show).unwrap();
        total = f.total;
        best = best.min(ms(t));
    }
    let f = search(disks, &Plan::read(text, &now), Sort::default(), &OnlyFiles, None);
    let t = Instant::now();
    let size = f.size(disks).unwrap();
    println!("{best:>7} ms  {total:>9}  {text}  ({} MB, {} ms)", mb(size), ms(t));
    if show < 100 {
        out.iter().for_each(|h| println!("    {}", disks[h.disk].path(h.entry)));
    }
    total
}

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let mut o = Options::default();
    let mut rest = vec![];
    for x in &a {
        match x.as_str() {
            "--folders" => o.by_folders = true,
            x if x.starts_with("--threads=") => o.threads = x[10..].parse().unwrap(),
            x if x.starts_with("--skip=") => o.skip.push(x[7..].into()),
            x => rest.push(x.to_string()),
        }
    }
    let rest: Vec<&str> = rest.iter().map(String::as_str).collect();
    match rest.as_slice() {
        ["disks"] => seekore::sys::disks().iter().for_each(|p| println!("{p:?}")),
        // Reads a disk, and keeps the index if a file is named.
        ["scan", root, keep @ ..] => {
            let d = read(root, &o);
            if let [f] = keep {
                let t = Instant::now();
                let n = d.save(f.as_ref()).unwrap();
                println!("saved in {} ms, {} MB", ms(t), mb(n));
                let t = Instant::now();
                let d = Disk::load(f.as_ref()).unwrap();
                println!("loaded in {} ms", ms(t));
                say(&d);
            }
            println!("memory of the program: {:?} MB", {
                let (a, b) = seekore::sys::memory();
                (mb(a), mb(b))
            });
        }
        // seek find <index files, with commas> <searches…>
        ["find", files, texts @ ..] => {
            let l: Vec<Disk> = files.split(',').map(|f| Disk::load(f.as_ref()).unwrap()).collect();
            let l: Vec<&Disk> = l.iter().collect();
            for t in texts {
                find(&l, t, if texts.len() == 1 { 20 } else { 100 });
            }
        }
        // What indexes take once they are loaded, each by a thread as in a program, and once they were sorted anew.
        ["memory", files] => {
            let say = |what: &str, l: &[Disk]| {
                let (now, most) = seekore::sys::memory();
                println!("{:>8} MB, at most {:>8} MB, {:>8} MB of it lists: {what}", mb(now), mb(most), mb(l.iter().map(|d| d.memory() as u64).sum()));
            };
            say("nothing", &[]);
            let t = Instant::now();
            let mut l: Vec<Disk> = std::thread::scope(|s| {
                let all: Vec<_> = files.split(',').map(|f| s.spawn(move || Disk::load(f.as_ref()).unwrap())).collect();
                all.into_iter().map(|t| t.join().unwrap()).collect()
            });
            say(&format!("loaded in {} ms", ms(t)), &l);
            for i in 0..l.len() {
                let t = Instant::now();
                l[i] = l[i].tidy().0;
                say(&format!("{} sorted anew in {} ms", l[i].about.root, ms(t)), &l);
            }
        }
        // Everything in an index, as `find <root> -printf '%p\t%s\t%T@\n'` would say it, but folders without a size.
        ["list", file] => {
            use std::io::Write;
            let d = Disk::load(file.as_ref()).unwrap();
            let mut out = std::io::BufWriter::new(std::io::stdout().lock());
            for e in (0..d.len() as u32).filter(|e| d.is_there(*e) && *e != d.root()) {
                let m = d.meta_but_id(e);
                let _ = out.write_all(&d.path_bytes(e));
                let _ = writeln!(out, "\t{}\t{}", if d.is_folder(e) { 0 } else { m.size }, m.time);
            }
        }
        // Says what changes, for so many seconds. After the second number of seconds, it lets go of the disk.
        ["watch", root, secs, go @ ..] => {
            let start = Instant::now();
            let k = seekore::watch::Keeper::start(root, o, None, move |k, n| match n {
                seekore::watch::News::Changed(c) => {
                    let d = k.disk();
                    // Gone ones still have their names, and the folder that they were in.
                    for (what, l) in [("+", &c.came), ("-", &c.went), ("~", &c.other)] {
                        l.iter().for_each(|e| println!("{:>7} ms {what} {} {}", start.elapsed().as_millis(), d.path(*e), d.size(*e)));
                    }
                }
                n => println!("{:>7} ms {n:?}", start.elapsed().as_millis()),
            })
            .unwrap();
            let secs: u64 = secs.parse().unwrap();
            let go = go.first().map_or(secs, |g| g.parse().unwrap());
            std::thread::sleep(std::time::Duration::from_secs(go));
            if go < secs {
                println!("let go: {}", k.kept.let_go(std::time::Duration::from_secs(5)));
                std::thread::sleep(std::time::Duration::from_secs(secs - go));
            }
            say(&k.kept.disk());
        }
        // Two ways to read the same disk must say the same.
        ["same", root] => {
            let (a, b) = (read(root, &o), read(root, &Options { by_folders: true, ..o.clone() }));
            compare(&a, &b);
        }
        _ => println!(
            "seek disks | scan <root> [<index file>] | find <index files> <searches…> | memory <index files> | list <index file> | same <root> | watch <root> <seconds> [<let go after>]\n  --folders --threads=<n> --skip=<folder>"
        ),
    }
}

fn compare(a: &Disk, b: &Disk) {
    let all = |d: &Disk| (0..d.len() as u32).filter(|e| d.is_there(*e)).map(|e| (d.path(e), e)).collect::<std::collections::HashMap<String, u32>>();
    let (x, y) = (all(a), all(b));
    let (only_a, only_b): (Vec<_>, Vec<_>) = (x.keys().filter(|k| !y.contains_key(*k)).collect(), y.keys().filter(|k| !x.contains_key(*k)).collect());
    let mut other = [0usize; 5];
    let mut shown = 0;
    for (p, e) in &x {
        let Some(f) = y.get(p) else { continue };
        let (m, n) = (a.meta(*e), b.meta(*f));
        let folder = a.is_folder(*e);
        let d = [!folder && m.size != n.size, m.time != n.time, m.made != n.made, m.attr != n.attr, false];
        d.iter().zip(&mut other).for_each(|(d, o)| *o += usize::from(*d));
        if d.contains(&true) && shown < 10 {
            shown += 1;
            println!("  {p}: {m:?} and {n:?}");
        }
    }
    println!(
        "only in the first {}, only in the second {}; different size {}, time {}, made {}, attributes {}",
        only_a.len(),
        only_b.len(),
        other[0],
        other[1],
        other[2],
        other[3]
    );
    only_a.iter().take(5).for_each(|p| println!("  first: {p}"));
    only_b.iter().take(5).for_each(|p| println!("  second: {p}"));
}
