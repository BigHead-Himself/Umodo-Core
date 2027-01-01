//! The index as a file, so that it is there at once when the computer starts, and only what changed meanwhile has to be
//! looked at.
//!
//! The first line says in JSON what it is about; behind it stand the lists, in blocks that are packed and checked on
//! their own, so that all threads can work on them. The file can always be made again from the disk: one that is
//! damaged, or that another version has written, is simply left aside. It holds the name of every file, so it belongs
//! beside the other private data of its user, and never into a folder that is shared.

use crate::bits::{Bits, Ranks};
use crate::disk::{About, Below, Disk, Ids, NONE, Part};
use crate::names::Names;
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use std::io::Write;
use std::path::Path;

const KIND: &str = "seekore/1";
/// Values in one block.
const BLOCK: usize = 1 << 17;

#[derive(Serialize, Deserialize)]
struct Head {
    umodo: String,
    about: About,
    root: u32,
    entries: usize,
    folders: usize,
    columns: Vec<Column>,
}

#[derive(Serialize, Deserialize)]
struct Column {
    column: String,
    count: usize,
    /// Bytes of one value.
    size: usize,
    /// For each block, how long it is and what its check is.
    blocks: Vec<(u32, u32)>,
}

trait Num: Copy + Send + Sync + Default {
    const SIZE: usize;
    fn put(self, out: &mut [u8]);
    fn get(b: &[u8]) -> Self;
    fn minus(self, o: Self) -> Self;
    fn plus(self, o: Self) -> Self;
}

macro_rules! num {
    ($($t:ty)*) => {$(
        impl Num for $t {
            const SIZE: usize = std::mem::size_of::<$t>();
            fn put(self, out: &mut [u8]) { out.copy_from_slice(&self.to_le_bytes()) }
            fn get(b: &[u8]) -> Self { <$t>::from_le_bytes(b.try_into().unwrap()) }
            fn minus(self, o: Self) -> Self { self.wrapping_sub(o) }
            fn plus(self, o: Self) -> Self { self.wrapping_add(o) }
        }
    )*};
}
num!(u8 u16 u32 u64);

/// Enough to notice a block that was only half written.
fn check(b: &[u8]) -> u32 {
    let mut h = 0xcbf2_9ce4_8422_2325u64 ^ b.len() as u64;
    let mut c = b.chunks_exact(8);
    for x in &mut c {
        h = (h ^ u64::from_le_bytes(x.try_into().unwrap())).wrapping_mul(0x9E37_79B9_7F4A_7C15).rotate_left(29);
    }
    for x in c.remainder() {
        h = (h ^ *x as u64).wrapping_mul(0x100_0000_01b3);
    }
    (h ^ h >> 32) as u32
}

struct Writer {
    columns: Vec<Column>,
    data: Vec<Vec<u8>>,
}

impl Writer {
    /// `steps`: the values rise, so what is kept is how much.
    fn put<T: Num>(&mut self, name: &str, v: &[T], steps: bool) {
        let blocks: Vec<Vec<u8>> = v
            .par_chunks(BLOCK)
            .map(|c| {
                // All first bytes, then all second ones: the same bytes stand side by side, and that packs well.
                let n = c.len();
                let mut raw = vec![0u8; n * T::SIZE];
                let mut one = [0u8; 8];
                let mut last = T::default();
                for (i, x) in c.iter().enumerate() {
                    let y = if steps { x.minus(last) } else { *x };
                    last = *x;
                    y.put(&mut one[..T::SIZE]);
                    for (k, b) in one[..T::SIZE].iter().enumerate() {
                        raw[k * n + i] = *b;
                    }
                }
                lz4_flex::block::compress(&raw)
            })
            .collect();
        self.columns.push(Column { column: name.into(), count: v.len(), size: T::SIZE, blocks: blocks.iter().map(|b| (b.len() as u32, check(b))).collect() });
        self.data.extend(blocks);
    }
}

struct Reader<'a> {
    columns: std::slice::Iter<'a, Column>,
    data: &'a [u8],
}

impl Reader<'_> {
    fn get<T: Num>(&mut self, name: &str, steps: bool) -> Result<Vec<T>, String> {
        let c = self
            .columns
            .next()
            .filter(|c| c.column == name && c.size == T::SIZE && c.blocks.len() == c.count.div_ceil(BLOCK))
            .ok_or_else(|| format!("the list {name} is missing"))?;
        let mut parts = Vec::with_capacity(c.blocks.len());
        for (len, sum) in &c.blocks {
            let (a, b) = self.data.split_at_checked(*len as usize).ok_or("the file ends too early")?;
            parts.push((a, *sum));
            self.data = b;
        }
        let mut out = vec![T::default(); c.count];
        out.par_chunks_mut(BLOCK).zip(parts).try_for_each(|(o, (b, sum))| {
            if check(b) != sum {
                return Err(format!("the list {name} is damaged"));
            }
            let n = o.len();
            let raw = lz4_flex::block::decompress(b, n * T::SIZE).map_err(|e| format!("the list {name} is damaged: {e}"))?;
            if raw.len() != n * T::SIZE {
                return Err(format!("the list {name} is too short"));
            }
            let mut one = [0u8; 8];
            let mut last = T::default();
            for (i, o) in o.iter_mut().enumerate() {
                for (k, b) in one[..T::SIZE].iter_mut().enumerate() {
                    *b = raw[k * n + i];
                }
                let x = T::get(&one[..T::SIZE]);
                last = if steps { last.plus(x) } else { x };
                *o = last;
            }
            Ok(())
        })?;
        Ok(out)
    }
}

impl Disk {
    /// Writes the index. What changed since it was sorted is sorted in first.
    pub fn save(&self, path: &Path) -> Result<u64, String> {
        if self.new.len() > 0 {
            return self.tidy().0.save(path);
        }
        let mut w = Writer { columns: vec![], data: vec![] };
        let b = &self.base;
        w.put("text", &b.names.text, false);
        w.put("at", &b.names.at, true);
        w.put("upper", &b.names.upper, false);
        w.put("odd", &b.names.odd, true);
        w.put("odd-at", &b.names.odd_at, true);
        w.put("raw", &b.names.raw, false);
        w.put("first", &b.first, true);
        w.put("starts", b.starts.words(), false);
        w.put("parent", &b.parent, false);
        w.put("size", &b.size, false);
        w.put("time", &b.time, false);
        w.put("made", &b.made, false);
        w.put("attr", &b.attr, false);
        w.put("gone", b.gone.words(), false);
        let mut big: Vec<(u32, u64)> = b.big.iter().map(|(a, b)| (*a, *b)).collect();
        big.sort_unstable();
        w.put("big", &big.iter().flat_map(|(a, b)| [*a as u64, *b]).collect::<Vec<u64>>(), false);
        w.put("dirs", &self.dirs, true);
        w.put("folders", self.base_dirs.words(), false);
        w.put("kids-at", &self.kids_at, true);
        w.put("kids", &self.kids, true);
        w.put("below", &self.below.iter().map(|b| b.size).collect::<Vec<u64>>(), false);
        w.put("kids-in", &self.below.iter().map(|b| b.kids).collect::<Vec<u32>>(), false);
        match &self.ids {
            Ids::ByEntry(v) => w.put("ids", v, false),
            Ids::ByRecord { first, more } => {
                w.put("records", first, false);
                w.put("more", &more.iter().flat_map(|(r, l)| [*r, l.len() as u32].into_iter().chain(l.iter().copied())).collect::<Vec<u32>>(), false);
            }
        }
        let head = Head { umodo: KIND.into(), about: self.about.clone(), root: self.root, entries: b.len(), folders: self.dirs.len(), columns: w.columns };
        let head = serde_json::to_string(&head).map_err(|e| e.to_string())?;
        let say = |e: std::io::Error| format!("{}: {e}", path.display());
        if let Some(d) = path.parent() {
            std::fs::create_dir_all(d).map_err(say)?;
        }
        // Written beside the old one, which is replaced when all is there.
        let new = path.with_extension("new");
        let mut f = std::io::BufWriter::with_capacity(1 << 20, std::fs::File::create(&new).map_err(say)?);
        f.write_all(head.as_bytes()).and_then(|_| f.write_all(b"\n")).map_err(say)?;
        for d in &w.data {
            f.write_all(d).map_err(say)?;
        }
        let f = f.into_inner().map_err(|e| say(e.into_error()))?;
        f.sync_all().map_err(say)?;
        let len = f.metadata().map_err(say)?.len();
        drop(f);
        umodo_formats::disk::replace(&new, path).map_err(say)?;
        Ok(len)
    }

    pub fn load(path: &Path) -> Result<Disk, String> {
        let file = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
        let end = memchr::memchr(b'\n', &file).ok_or("no index")?;
        let head: Head = serde_json::from_slice(&file[..end]).map_err(|e| format!("no index of this version: {e}"))?;
        if head.umodo != KIND {
            return Err(format!("the index is {}, not {KIND}", head.umodo));
        }
        let n = head.entries;
        let mut r = Reader { columns: head.columns.iter(), data: &file[end + 1..] };
        let names = Names {
            text: r.get("text", false)?,
            at: r.get("at", true)?,
            upper: r.get("upper", false)?,
            odd: r.get("odd", true)?,
            odd_at: r.get("odd-at", true)?,
            raw: r.get("raw", false)?,
        };
        let first = r.get("first", true)?;
        let starts = Bits::from_words(r.get("starts", false)?, n);
        let ranks = Ranks::new(&starts);
        let base = Part {
            names,
            first,
            starts,
            ranks,
            parent: r.get("parent", false)?,
            size: r.get("size", false)?,
            time: r.get("time", false)?,
            made: r.get("made", false)?,
            attr: r.get("attr", false)?,
            gone: Bits::from_words(r.get("gone", false)?, n),
            big: r.get::<u64>("big", false)?.as_chunks::<2>().0.iter().map(|c| (c[0] as u32, c[1])).collect(),
        };
        let dirs: Vec<u32> = r.get("dirs", true)?;
        let base_dirs = Bits::from_words(r.get("folders", false)?, n);
        let kids_at: Vec<u32> = r.get("kids-at", true)?;
        let kids: Vec<u32> = r.get("kids", true)?;
        let below: Vec<Below> =
            r.get::<u64>("below", false)?.into_iter().zip(r.get::<u32>("kids-in", false)?).map(|(size, kids)| Below { size, kids }).collect();
        let ids = if head.columns.iter().any(|c| c.column == "ids") {
            Ids::ByEntry(r.get("ids", false)?)
        } else {
            let first = r.get("records", false)?;
            let more: Vec<u32> = r.get("more", false)?;
            let (mut map, mut i) = (rustc_hash::FxHashMap::default(), 0);
            while i + 1 < more.len() {
                let len = more[i + 1] as usize;
                map.insert(more[i], more.get(i + 2..i + 2 + len).ok_or("the list more is damaged")?.to_vec());
                i += 2 + len;
            }
            Ids::ByRecord { first, more: map }
        };
        let same = [base.parent.len(), base.size.len(), base.time.len(), base.made.len(), base.attr.len()].iter().all(|l| *l == n);
        if !same
            || dirs.len() != head.folders
            || kids_at.len() != dirs.len() + 1
            || below.len() != dirs.len()
            || head.root as usize >= dirs.len()
            || dirs[head.root as usize] == NONE
        {
            return Err("the lists of the index don't fit together".into());
        }
        Ok(Disk::from_parts(head.about, base, dirs, base_dirs, kids_at, kids, below, ids, head.root))
    }
}
