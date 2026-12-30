//! From what a scanner has seen to a sorted index.

use crate::bits::{Bits, Ranks};
use crate::disk::{About, Below, Disk, Ids, Meta, NONE, Part, attr, path_parts};
use crate::names::{Names, order, sort_key};
use rayon::prelude::*;
use rustc_hash::FxHashMap;

/// What a scanner has seen, some ten thousand entries at a time, in any order.
#[derive(Clone, Debug, Default)]
pub struct Batch {
    names: Vec<u8>,
    list: Vec<Seen>,
}

#[derive(Clone, Copy, Debug)]
struct Seen {
    /// Numbers that the scanner gave to the folder that it is in and, if it is a folder, to itself.
    parent: u32,
    own: u32,
    name: u32,
    meta: Meta,
}

impl Batch {
    /// `own` is [`NONE`] for files. The name is in UTF-8, or in whatever bytes the disk has.
    pub fn push(&mut self, parent: u32, own: u32, name: &[u8], meta: Meta) {
        self.list.push(Seen { parent, own, name: self.names.len() as u32, meta });
        self.names.extend_from_slice(name);
    }

    pub fn len(&self) -> usize {
        self.list.len()
    }

    pub fn is_empty(&self) -> bool {
        self.list.is_empty()
    }

    /// Its folder, its own number, its name and what it is like.
    pub(crate) fn get(&self, i: usize) -> (u32, u32, &[u8], Meta) {
        let s = &self.list[i];
        (s.parent, s.own, self.name(i), s.meta)
    }

    fn name(&self, i: usize) -> &[u8] {
        let end = self.list.get(i + 1).map_or(self.names.len(), |s| s.name as usize);
        &self.names[self.list[i].name as usize..end]
    }
}

/// Entries whose names were already put together.
#[derive(Default)]
struct Pile {
    names: Names,
    /// For each entry the number of its name.
    name: Vec<u32>,
    parent: Vec<u32>,
    own: Vec<u32>,
    meta: Vec<Meta>,
}

impl Pile {
    fn of(b: Batch) -> Pile {
        let mut p = Pile {
            names: Names::new(),
            name: Vec::with_capacity(b.len()),
            parent: Vec::with_capacity(b.len()),
            own: Vec::with_capacity(b.len()),
            meta: Vec::with_capacity(b.len()),
        };
        let mut known: FxHashMap<&[u8], u32> = FxHashMap::with_capacity_and_hasher(b.len() / 2, Default::default());
        for (i, s) in b.list.iter().enumerate() {
            let name = b.name(i);
            let n = *known.entry(name).or_insert_with(|| {
                p.names.push(name);
                p.names.len() as u32 - 1
            });
            p.name.push(n);
            p.parent.push(s.parent);
            p.own.push(s.own);
            p.meta.push(s.meta);
        }
        p
    }
}

/// Which numbers the disk uses for its files, and how changes will be reported.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Numbers {
    /// Each entry has one.
    Any,
    /// Records of an NTFS table.
    Records,
}

/// Sorts everything into an index. `root` is the scanner's number for the topmost folder; that folder itself isn't in
/// the batches.
pub fn build(about: About, root: u32, root_meta: Meta, numbers: Numbers, batches: Vec<Batch>) -> Disk {
    build_numbered(about, root, root_meta, numbers, batches).0
}

/// Also says which number each folder has in the index: `[scanner's number] -> number`.
pub(crate) fn build_numbered(about: About, root: u32, root_meta: Meta, numbers: Numbers, batches: Vec<Batch>) -> (Disk, Vec<u32>) {
    let mut piles: Vec<Pile> = batches.into_par_iter().filter(|b| !b.is_empty()).map(Pile::of).collect();
    // The topmost folder, and the ones above it, which are only there for the paths.
    let most = piles.par_iter().map(|p| p.own.iter().filter(|o| **o != NONE).max().copied().unwrap_or(0)).max().unwrap_or(0).max(root);
    let parts = path_parts(&about.root);
    let mut top = Pile { names: Names::new(), ..Default::default() };
    let mut above = NONE;
    for (i, name) in parts.iter().enumerate() {
        let last = i + 1 == parts.len();
        let own = if last { root } else { most + 1 + i as u32 };
        top.names.push(name.as_bytes());
        top.name.push(i as u32);
        top.parent.push(above);
        top.own.push(own);
        top.meta.push(Meta { attr: root_meta.attr | attr::FOLDER, ..if last { root_meta } else { Meta::default() } });
        above = own;
    }
    let hidden = parts.len() - 1;
    piles.push(top);
    assemble(about, root, numbers, piles, hidden)
}

/// `hidden`: how many entries of the last pile are only there for the paths.
fn assemble(about: About, root: u32, numbers: Numbers, piles: Vec<Pile>, hidden: usize) -> (Disk, Vec<u32>) {
    // All names in their order, each once.
    let mut refs: Vec<(u64, u64, u32, u32)> = piles
        .par_iter()
        .enumerate()
        .flat_map_iter(|(k, p)| {
            // Names that no entry has any more are left out.
            let mut used = Bits::none(p.names.len());
            p.name.iter().for_each(|n| used.set(*n));
            let used: Vec<u32> = used.iter().collect();
            used.into_iter().map(move |i| {
                let key = sort_key(p.names.folded(i as usize));
                ((key >> 64) as u64, key as u64, k as u32, i)
            })
        })
        .collect();
    let name = |r: &(u64, u64, u32, u32)| (&piles[r.2 as usize].names, r.3 as usize);
    refs.par_sort_unstable_by(|a, b| {
        (a.0, a.1).cmp(&(b.0, b.1)).then_with(|| {
            let ((m, i), (n, j)) = (name(a), name(b));
            order((m.folded(i), &m.exact(i)), (n.folded(j), &n.exact(j)))
        })
    });
    let new: Vec<bool> = (0..refs.len())
        .into_par_iter()
        .map(|k| {
            k == 0 || {
                let (a, b) = (&refs[k - 1], &refs[k]);
                let ((m, i), (n, j)) = (name(a), name(b));
                (a.0, a.1) != (b.0, b.1) || m.folded(i) != n.folded(j) || m.exact(i) != n.exact(j)
            }
        })
        .collect();
    let mut to: Vec<Vec<u32>> = piles.iter().map(|p| vec![0; p.names.len()]).collect();
    let mut kept: Vec<(u32, u32)> = Vec::with_capacity(refs.len());
    for (r, new) in refs.iter().zip(&new) {
        if *new {
            kept.push((r.2, r.3));
        }
        to[r.2 as usize][r.3 as usize] = kept.len() as u32 - 1;
    }
    drop((refs, new));
    let pieces: Vec<Names> = kept
        .par_chunks(1 << 16)
        .map(|c| {
            let mut n = Names::new();
            c.iter().for_each(|(k, i)| n.copy(&piles[*k as usize].names, *i as usize));
            n
        })
        .collect();
    let mut names = Names::with_room(&pieces);
    pieces.iter().for_each(|p| names.append(p));
    drop(pieces);

    // Entries take the places of their names, one after the other.
    let total: usize = piles.iter().map(|p| p.name.len()).sum();
    let mut first = vec![0u32; kept.len() + 1];
    for (p, to) in piles.iter().zip(&to) {
        p.name.iter().for_each(|n| first[to[*n as usize] as usize + 1] += 1);
    }
    drop(kept);
    for k in 1..first.len() {
        first[k] += first[k - 1];
    }
    let mut next = first.clone();
    let place: Vec<Vec<u32>> = piles
        .iter()
        .zip(&to)
        .map(|(p, to)| {
            p.name
                .iter()
                .map(|n| {
                    let k = &mut next[to[*n as usize] as usize];
                    *k += 1;
                    *k - 1
                })
                .collect()
        })
        .collect();
    drop((next, to));
    let mut starts = Bits::none(total);
    first[..first.len() - 1].iter().for_each(|f| starts.set(*f));

    // One list for each thing that is known. Each is filled by a thread of its own.
    fn column<T: Copy + Default + Send>(total: usize, piles: &[Pile], place: &[Vec<u32>], get: impl Fn(&Meta) -> T) -> Vec<T> {
        let mut out = vec![T::default(); total];
        for (p, at) in piles.iter().zip(place) {
            for (m, i) in p.meta.iter().zip(at) {
                out[*i as usize] = get(m);
            }
        }
        out
    }
    let ((size, time), (made, (attrs, ids))) = rayon::join(
        || {
            rayon::join(
                || column(total, &piles, &place, |m| if m.attr & attr::FOLDER != 0 { 0 } else { m.size.min(NONE as u64) as u32 }),
                || column(total, &piles, &place, |m| m.time),
            )
        },
        || {
            rayon::join(
                || column(total, &piles, &place, |m| m.made),
                || {
                    rayon::join(
                        || column(total, &piles, &place, |m| m.attr),
                        || match numbers {
                            Numbers::Any => Ids::ByEntry(column(total, &piles, &place, |m| m.id)),
                            Numbers::Records => {
                                let most = piles.iter().flat_map(|p| p.meta.iter().map(|m| m.id)).max().unwrap_or(0);
                                let (mut first, mut more) = (vec![NONE; most as usize + 1], FxHashMap::<u32, Vec<u32>>::default());
                                for (p, at) in piles.iter().zip(&place) {
                                    for (m, i) in p.meta.iter().zip(at).filter(|x| x.0.id != 0) {
                                        let f = &mut first[m.id as usize];
                                        if *f == NONE { *f = *i } else { more.entry(m.id).or_default().push(*i) }
                                    }
                                }
                                Ids::ByRecord { first, more }
                            }
                        },
                    )
                },
            )
        },
    );
    let mut big = FxHashMap::default();
    for (p, at) in piles.iter().zip(&place) {
        for (m, i) in p.meta.iter().zip(at).filter(|x| x.0.size >= NONE as u64 && x.0.attr & attr::FOLDER == 0) {
            big.insert(*i, m.size);
        }
    }

    // Folders are numbered in the order of their names.
    let base_dirs =
        Bits::from_words(attrs.par_chunks(64).map(|c| c.iter().enumerate().fold(0, |w, (i, a)| w | (u64::from(a & attr::FOLDER) << i))).collect(), total);
    let ranks = Ranks::new(&base_dirs);
    let dirs: Vec<u32> = base_dirs.iter().collect();
    let most = piles.iter().flat_map(|p| p.own.iter()).filter(|o| **o != NONE).max().copied().unwrap_or(0);
    let mut numbers_of = vec![NONE; most as usize + 1];
    for (p, at) in piles.iter().zip(&place) {
        for (o, i) in p.own.iter().zip(at).filter(|x| *x.0 != NONE) {
            numbers_of[*o as usize] = ranks.before(&base_dirs, *i) as u32;
        }
    }
    let mut parent = vec![NONE; total];
    for (p, at) in piles.iter().zip(&place) {
        for (o, i) in p.parent.iter().zip(at) {
            parent[*i as usize] = numbers_of.get(*o as usize).copied().unwrap_or(NONE);
        }
    }
    let root = numbers_of[root as usize];
    let tops: Vec<u32> = piles.last().map(|p| p.name.len()).map(|n| place.last().unwrap()[..n.min(hidden)].to_vec()).unwrap_or_default();
    drop((piles, place));

    // Damaged disks have folders that lead nowhere or in a circle: what doesn't come up at the root isn't there.
    let depth = depths(&dirs, &parent, root);
    let mut gone = Bits::from_words(
        parent
            .par_chunks(64)
            .enumerate()
            .map(|(c, l)| {
                l.iter()
                    .enumerate()
                    .fold(0u64, |w, (i, p)| w | (u64::from(if *p == NONE { dirs[root as usize] as usize != c * 64 + i } else { depth[*p as usize] == 0 }) << i))
            })
            .collect(),
        total,
    );
    tops.iter().for_each(|e| gone.set(*e));

    // What is in each folder. Going through the entries in their order leaves the kids in the order of their names.
    let mut kids_at = vec![0u32; dirs.len() + 1];
    let there = |e: usize| !gone.get(e as u32);
    for (_, p) in parent.iter().enumerate().filter(|(e, p)| **p != NONE && there(*e)) {
        kids_at[*p as usize + 1] += 1;
    }
    for k in 1..kids_at.len() {
        kids_at[k] += kids_at[k - 1];
    }
    let mut next = kids_at.clone();
    let mut kids = vec![0u32; *kids_at.last().unwrap() as usize];
    let mut below: Vec<Below> = (0..dirs.len()).map(|d| Below { size: 0, kids: kids_at[d + 1] - kids_at[d] }).collect();
    for (e, p) in parent.iter().enumerate().filter(|(e, p)| **p != NONE && there(*e)) {
        let k = &mut next[*p as usize];
        kids[*k as usize] = e as u32;
        *k += 1;
        below[*p as usize].size += match size[e] {
            NONE => big.get(&(e as u32)).copied().unwrap_or(0),
            s => s as u64,
        };
    }
    drop(next);
    // From the deepest folders up.
    let deepest = depth.iter().max().copied().unwrap_or(0) as usize;
    let mut levels: Vec<Vec<u32>> = vec![vec![]; deepest + 1];
    depth.iter().enumerate().for_each(|(d, n)| levels[*n as usize].push(d as u32));
    for l in levels.iter().skip(2).rev() {
        for d in l {
            let up = parent[dirs[*d as usize] as usize];
            if up != NONE {
                below[up as usize].size += below[*d as usize].size;
            }
        }
    }

    let ranks = Ranks::new(&starts);
    let base = Part { names, first, starts, ranks, parent, size, time, made, attr: attrs, big, gone };
    (Disk::from_parts(about, base, dirs, base_dirs, kids_at, kids, below, ids, root), numbers_of)
}

/// How deep each folder is, from 1 for the topmost; 0 for those that don't come up at the root.
fn depths(dirs: &[u32], parent: &[u32], root: u32) -> Vec<u32> {
    const OPEN: u32 = u32::MAX;
    let mut depth = vec![OPEN; dirs.len()];
    // The folders above the root are part of its paths.
    let mut above = vec![];
    let mut d = root;
    while d != NONE && above.len() < 1000 {
        above.push(d);
        d = parent[dirs[d as usize] as usize];
    }
    above.iter().rev().enumerate().for_each(|(i, d)| depth[*d as usize] = i as u32 + 1);
    let mut way = vec![];
    for d in 0..dirs.len() as u32 {
        let mut at = d;
        while depth[at as usize] == OPEN {
            // On the way: whoever comes here again goes in a circle.
            depth[at as usize] = 0;
            way.push(at);
            let up = parent[dirs[at as usize] as usize];
            if up == NONE {
                break;
            }
            at = up;
        }
        let mut n = if way.last() == Some(&at) || way.contains(&at) { 0 } else { depth[at as usize] };
        for x in way.drain(..).rev() {
            n = if n == 0 { 0 } else { n + 1 };
            depth[x as usize] = n;
        }
    }
    depth
}

impl Disk {
    /// Sorts what has changed in between the rest. The entries have other numbers afterwards. The second thing that comes
    /// back is for watchers: the new number of each folder.
    pub fn tidy(&self) -> (Disk, Vec<u32>) {
        let n = self.base.len();
        let mut ids = vec![0u32; self.len()];
        match &self.ids {
            Ids::ByEntry(v) => ids.copy_from_slice(v),
            Ids::ByRecord { first, more } => {
                first.iter().enumerate().filter(|x| *x.1 != NONE).for_each(|(r, e)| ids[*e as usize] = r as u32);
                more.iter().for_each(|(r, l)| l.iter().filter(|e| **e != NONE).for_each(|e| ids[*e as usize] = *r));
            }
        }
        let parts = path_parts(&self.about.root);
        let hidden = parts.len() - 1;
        let pile = |p: &Part, from: usize| {
            let mut out = Pile { names: p.names.clone(), ..Default::default() };
            for i in 0..p.len() as u32 {
                let e = from as u32 + i;
                if p.gone.get(i) {
                    continue;
                }
                out.name.push(p.name(i) as u32);
                out.parent.push(p.parent[i as usize]);
                out.own.push(self.folder(e).unwrap_or(NONE));
                out.meta.push(Meta {
                    size: if p.attr[i as usize] & attr::FOLDER != 0 { 0 } else { p.size(i) },
                    time: p.time[i as usize],
                    made: p.made[i as usize],
                    attr: p.attr[i as usize],
                    id: ids[e as usize],
                });
            }
            out
        };
        let (a, b) = rayon::join(|| pile(&self.base, 0), || pile(&self.new, n));
        // The folders above the root count as gone, but belong to its path.
        let mut top = Pile { names: Names::new(), ..Default::default() };
        let mut d = self.root;
        let mut above = vec![];
        for _ in 0..hidden {
            d = self.part(self.dirs[d as usize]).0.parent[self.part(self.dirs[d as usize]).1 as usize];
            above.push(d);
        }
        for (i, d) in above.iter().rev().enumerate() {
            top.names.push(parts[i].as_bytes());
            top.name.push(i as u32);
            top.parent.push(if i == 0 { NONE } else { above[hidden - i] });
            top.own.push(*d);
            top.meta.push(Meta { attr: attr::FOLDER, ..Default::default() });
        }
        let numbers = if matches!(self.ids, Ids::ByRecord { .. }) { Numbers::Records } else { Numbers::Any };
        assemble(self.about.clone(), self.root, numbers, vec![a, b, top], hidden)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_damaged_disk() {
        let about = About { root: "X:/".into(), ..Default::default() };
        let mut b = Batch::default();
        let f = Meta { attr: attr::FOLDER, ..Default::default() };
        let one = Meta { size: 1, ..Default::default() };
        b.push(5, 10, b"good", f);
        b.push(10, NONE, b"file", one);
        // Two folders that are in each other, one that is in itself, one in a folder that isn't there.
        b.push(21, 20, b"a", f);
        b.push(20, 21, b"b", f);
        b.push(20, NONE, b"lost", one);
        b.push(30, 30, b"self", f);
        b.push(30, NONE, b"lost too", one);
        b.push(77, 40, b"orphan", f);
        b.push(40, NONE, b"lost as well", one);
        b.push(5, NONE, b"file", Meta { size: 5 << 32, ..one });
        let d = build(about, 5, f, Numbers::Any, vec![b]);
        let mut all: Vec<String> = (0..d.len() as u32).filter(|e| d.is_there(*e)).map(|e| d.path(e)).collect();
        all.sort();
        assert_eq!(all, ["X:/", "X:/file", "X:/good", "X:/good/file"]);
        assert_eq!(d.size(d.root()), (5 << 32) + 1);
        assert_eq!(d.find_path("x:\\GOOD\\file").map(|e| d.size(e)), Some(1));
        assert_eq!(d.find_path("X:/a"), None);
        assert_eq!(d.kids(d.root()).len(), 2);
        let t = d.tidy().0;
        assert_eq!((t.len(), t.count(), t.size(t.root())), (4, 4, (5 << 32) + 1));
    }
}
