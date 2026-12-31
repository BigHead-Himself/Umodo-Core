//! What was searched before, also before the last restart: a small file for each search, as saved ones are, in a folder that
//! is only about this computer.

use crate::shelf::Saved;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use umodo_formats::doc::File;
use umodo_formats::time::{Now, read_when};
use umodo_formats::types::info::Seek;

/// The earlier searches of an app. The newest is the last one.
#[derive(Default)]
pub struct Past {
    open: bool,
    folder: Option<PathBuf>,
    /// How many bytes they may take. The oldest make room for new ones.
    most: u64,
    all: Vec<(i64, PathBuf, u64)>,
    read: HashMap<i64, Option<Saved>>,
}

/// The time that the name of such a file says: "2026-12-31 14.02.11.250".
fn time_of(p: &Path) -> Option<i64> {
    let s = p.file_stem()?.to_str()?;
    let (d, t) = s.split_once(' ')?;
    let mut t = t.splitn(4, '.');
    let text = format!("{d}T{}:{}:{}.{}Z", t.next()?, t.next()?, t.next()?, t.next().unwrap_or("0"));
    read_when(&text, &Now::here()).map(|s| s.from)
}

fn name_of(at: i64) -> String {
    let s = umodo_formats::time::utc_text(at / 1000 * 1000);
    let (d, t) = s.trim_end_matches('Z').split_once('T').unwrap_or((&s, "0"));
    let t = t.replace(':', ".");
    format!("{d} {t}{}.seek", if t.matches('.').count() < 3 { ".0" } else { "" })
}

impl Past {
    pub fn open(folder: Option<&Path>, most: u64) -> Past {
        let mut all: Vec<(i64, PathBuf, u64)> = folder.and_then(|f| std::fs::read_dir(f).ok()).into_iter().flatten().flatten()
            .filter(|e| e.path().extension().is_some_and(|x| x == "seek"))
            .filter_map(|e| Some((time_of(&e.path())?, e.path(), e.metadata().map_or(0, |m| m.len()))))
            .collect();
        all.sort();
        let mut p = Past { open: true, folder: folder.map(Into::into), most, all, read: HashMap::new() };
        p.make_room();
        p
    }

    pub fn is_open(&self) -> bool {
        self.open
    }

    /// Writes one down that somebody has gone on from. The time that it goes by from now on.
    pub fn keep(&mut self, at: i64, seek: &Seek) -> i64 {
        let Some(d) = self.folder.clone().filter(|_| self.most > 0) else { return at };
        // While the clock stands still, as in demonstrations, all of them would have the same name.
        let mut at = at / 1000 * 1000;
        while self.all.iter().any(|a| a.0 == at) {
            at += 1000;
        }
        let p = d.join(name_of(at));
        if std::fs::create_dir_all(&d).is_ok() && File::new(seek.clone()).save(&p).is_ok() {
            let size = std::fs::metadata(&p).map_or(0, |m| m.len());
            self.all.push((at, p, size));
            self.all.sort();
            self.make_room();
        }
        at
    }

    fn make_room(&mut self) {
        let mut sum: u64 = self.all.iter().map(|a| a.2).sum();
        let n = self.all.iter().take_while(|a| { let over = sum > self.most; sum -= a.2.min(sum); over }).count();
        for (at, p, _) in self.all.drain(..n) {
            let _ = std::fs::remove_file(p);
            self.read.remove(&at);
        }
    }

    /// When each of them was made, the newest first.
    pub fn times(&self) -> impl Iterator<Item = i64> + '_ {
        self.all.iter().rev().map(|a| a.0)
    }

    pub fn get(&mut self, at: i64) -> Option<Saved> {
        let p = self.all.iter().find(|a| a.0 == at)?.1.clone();
        self.read.entry(at).or_insert_with(|| {
            let f = File::<Seek>::load(&p).ok()?;
            Some(Saved { icon: "search".into(), seek: f.data, path: Some(p), made: at, ..Default::default() })
        }).clone()
    }

    /// Forgets all of them.
    pub fn clear(&mut self) {
        for (_, p, _) in self.all.drain(..) {
            let _ = std::fs::remove_file(p);
        }
        self.read.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use umodo_formats::types::info::Search;

    #[test]
    fn earlier_searches_come_back() {
        let d = std::env::temp_dir().join(format!("umodo-past-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let mut p = Past::open(Some(&d), 10_000_000);
        let one = |s: &str| Seek { search: Some(Search { find: Some(s.into()), ..Default::default() }), ..Default::default() };
        let t = 1_798_725_731_250_000;
        assert_eq!(time_of(Path::new(&name_of(t))), Some(t));
        for n in 0..5 {
            p.keep(t + n * 1_000_000, &one(&format!("word{n}")));
        }
        // Another time, all of them are there, the newest first.
        let mut p = Past::open(Some(&d), 10_000_000);
        let l: Vec<i64> = p.times().collect();
        assert_eq!((l.len(), l[0]), (5, t + 4_000_000));
        assert_eq!(p.get(l[1]).unwrap().seek.search.unwrap().find.as_deref(), Some("word3"));
        // The oldest make room.
        let size = p.all[0].2;
        let p = Past::open(Some(&d), size * 2 + 5);
        assert_eq!(p.times().count(), 2);
        assert_eq!(std::fs::read_dir(&d).unwrap().count(), 2);
        let mut p = Past::open(Some(&d), 10_000_000);
        p.clear();
        assert_eq!(std::fs::read_dir(&d).unwrap().count(), 0);
        let _ = std::fs::remove_dir_all(&d);
    }
}
