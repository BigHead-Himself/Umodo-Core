//! Sets of entries: one bit for each, or a list of a few.

use rayon::iter::Either;
use rayon::prelude::*;

/// A set of numbers below `len`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Bits {
    words: Vec<u64>,
    len: usize,
}

impl Bits {
    pub fn none(len: usize) -> Bits {
        Bits { words: vec![0; len.div_ceil(64)], len }
    }

    pub fn all(len: usize) -> Bits {
        let mut b = Bits { words: vec![!0; len.div_ceil(64)], len };
        b.trim();
        b
    }

    /// Bits behind the end stay 0, so that they are never counted.
    fn trim(&mut self) {
        if !self.len.is_multiple_of(64)
            && let Some(w) = self.words.last_mut()
        {
            *w &= (1 << (self.len % 64)) - 1;
        }
    }

    pub fn from_words(words: Vec<u64>, len: usize) -> Bits {
        let mut b = Bits { words, len };
        b.words.resize(len.div_ceil(64), 0);
        b.trim();
        b
    }

    pub fn len(&self) -> usize {
        self.len
    }

    pub fn is_empty(&self) -> bool {
        self.words.iter().all(|w| *w == 0)
    }

    pub fn words(&self) -> &[u64] {
        &self.words
    }

    pub fn words_mut(&mut self) -> &mut [u64] {
        &mut self.words
    }

    /// Also asked for entries that came after these were made.
    #[inline]
    pub fn get(&self, i: u32) -> bool {
        self.words.get(i as usize / 64).is_some_and(|w| w >> (i % 64) & 1 != 0)
    }

    #[inline]
    pub fn set(&mut self, i: u32) {
        self.words[i as usize / 64] |= 1 << (i % 64);
    }

    #[inline]
    pub fn clear(&mut self, i: u32) {
        self.words[i as usize / 64] &= !(1 << (i % 64));
    }

    #[inline]
    pub fn put(&mut self, i: u32, on: bool) {
        if on { self.set(i) } else { self.clear(i) }
    }

    pub fn push(&mut self, on: bool) {
        self.len += 1;
        if self.words.len() * 64 < self.len {
            self.words.push(0);
        }
        if on {
            self.set(self.len as u32 - 1);
        }
    }

    pub fn resize(&mut self, len: usize) {
        self.words.resize(len.div_ceil(64), 0);
        self.len = len;
        self.trim();
    }

    pub fn and(&mut self, o: &Bits) {
        self.words.iter_mut().zip(&o.words).for_each(|(a, b)| *a &= b);
    }

    pub fn or(&mut self, o: &Bits) {
        self.words.iter_mut().zip(&o.words).for_each(|(a, b)| *a |= b);
    }

    pub fn without(&mut self, o: &Bits) {
        self.words.iter_mut().zip(&o.words).for_each(|(a, b)| *a &= !b);
    }

    pub fn flip(&mut self) {
        self.words.iter_mut().for_each(|w| *w = !*w);
        self.trim();
    }

    pub fn count(&self) -> usize {
        self.words.iter().map(|w| w.count_ones() as usize).sum()
    }

    pub fn iter(&self) -> impl Iterator<Item = u32> + '_ {
        self.words.iter().enumerate().flat_map(|(i, w)| Ones(*w).map(move |b| i as u32 * 64 + b))
    }
}

/// The places of the ones in a word.
pub struct Ones(pub u64);

impl Iterator for Ones {
    type Item = u32;
    #[inline]
    fn next(&mut self) -> Option<u32> {
        if self.0 == 0 {
            return None;
        }
        let b = self.0.trailing_zeros();
        self.0 &= self.0 - 1;
        Some(b)
    }
}

/// A set of entries that takes no more room than what is in it needs: a list while these are few, and one bit for each entry that
/// there is once they are many.
#[derive(Clone, Debug)]
pub enum Set {
    /// In their order, each once.
    Few(Vec<u32>),
    Many(Bits),
}

/// So many of `len` entries are still few: as a list, they take at most an eighth of the room of the bits.
fn few(len: usize) -> usize {
    (len / 256).max(64)
}

impl Set {
    /// `l`: in their order, each once. `len`: how many entries there are.
    pub fn of(mut l: Vec<u32>, len: usize) -> Set {
        if l.len() > 2 * few(len) {
            let mut b = Bits::none(len);
            l.iter().for_each(|i| b.set(*i));
            return Set::Many(b);
        }
        l.shrink_to_fit();
        Set::Few(l)
    }

    pub fn count(&self) -> usize {
        match self {
            Set::Few(l) => l.len(),
            Set::Many(b) => b.count(),
        }
    }

    /// Also asked for entries that came after it was made.
    #[inline]
    pub fn get(&self, i: u32) -> bool {
        match self {
            Set::Few(l) => l.binary_search(&i).is_ok(),
            Set::Many(b) => b.get(i),
        }
    }

    /// Puts one in, or takes it out. `len`: how many entries there are by now. Is that new?
    pub fn put(&mut self, i: u32, on: bool, len: usize) -> bool {
        match self {
            Set::Few(l) => match (l.binary_search(&i), on) {
                (Ok(k), false) => {
                    l.remove(k);
                    true
                }
                (Err(k), true) => {
                    l.insert(k, i);
                    if l.len() > 2 * few(len) {
                        *self = Set::of(std::mem::take(l), len);
                    }
                    true
                }
                _ => false,
            },
            Set::Many(b) => {
                if b.len() < len {
                    b.resize(len);
                }
                let new = b.get(i) != on;
                if new {
                    b.put(i, on);
                }
                new
            }
        }
    }

    pub fn clear(&mut self, i: u32) {
        self.put(i, false, 0);
    }

    /// All of them, in their order.
    pub fn iter(&self) -> impl Iterator<Item = u32> + '_ {
        let (l, b) = match self {
            Set::Few(l) => (&l[..], None),
            Set::Many(b) => (&[][..], Some(b)),
        };
        l.iter().copied().chain(b.into_iter().flat_map(|b| b.iter()))
    }

    /// The same for all processors together.
    pub fn par(&self) -> impl ParallelIterator<Item = u32> + '_ {
        match self {
            Set::Few(l) => Either::Left(l.par_iter().copied().with_min_len(1024)),
            Set::Many(b) => {
                let words = b.words().par_iter().enumerate().with_min_len(512);
                Either::Right(words.flat_map_iter(|(i, w)| Ones(*w).map(move |x| i as u32 * 64 + x)))
            }
        }
    }

    /// Bytes of memory behind it.
    pub fn bytes(&self) -> usize {
        match self {
            Set::Few(l) => l.capacity() * 4,
            Set::Many(b) => b.words.capacity() * 8,
        }
    }
}

impl From<Bits> for Set {
    fn from(b: Bits) -> Set {
        let n = b.count();
        if n > few(b.len()) {
            return Set::Many(b);
        }
        let mut l = Vec::with_capacity(n);
        l.extend(b.iter());
        Set::Few(l)
    }
}

/// The same entries, however they are kept.
impl PartialEq for Set {
    fn eq(&self, o: &Set) -> bool {
        match (self, o) {
            (Set::Few(a), Set::Few(b)) => a == b,
            (Set::Many(a), Set::Many(b)) => {
                let (a, b) = (a.words(), b.words());
                let n = a.len().min(b.len());
                a[..n] == b[..n] && a[n..].iter().chain(&b[n..]).all(|w| *w == 0)
            }
            _ => self.count() == o.count() && self.iter().eq(o.iter()),
        }
    }
}

/// Sets the bits `from..to` in words of which the first one stands for the numbers from `base` on.
#[inline]
pub fn set_run(words: &mut [u64], base: usize, from: usize, to: usize) {
    let (a, b) = (from - base, to - base);
    if b == a + 1 {
        words[a / 64] |= 1 << (a % 64);
        return;
    }
    if a >= b {
        return;
    }
    let (first, last) = (a / 64, (b - 1) / 64);
    let head = !0u64 << (a % 64);
    let tail = !0u64 >> (63 - (b - 1) % 64);
    if first == last {
        words[first] |= head & tail;
    } else {
        words[first] |= head;
        words[first + 1..last].iter_mut().for_each(|w| *w = !0);
        words[last] |= tail;
    }
}

/// How many ones there are before every 512th bit, so that the n-th one and the number of one are found at once.
#[derive(Clone, Debug, Default)]
pub struct Ranks(Vec<u32>);

impl Ranks {
    pub fn new(b: &Bits) -> Ranks {
        let mut sum = 0;
        let mut out = Vec::with_capacity(b.words.len() / 8 + 2);
        for c in b.words.chunks(8) {
            out.push(sum);
            sum += c.iter().map(|w| w.count_ones()).sum::<u32>();
        }
        out.push(sum);
        Ranks(out)
    }

    pub fn total(&self) -> usize {
        self.0.last().copied().unwrap_or(0) as usize
    }

    /// How many ones there are before `i`.
    #[inline]
    pub fn before(&self, b: &Bits, i: u32) -> usize {
        let w = i as usize / 64;
        let mut n = self.0[w / 8] as usize;
        for x in &b.words[w / 8 * 8..w] {
            n += x.count_ones() as usize;
        }
        if !i.is_multiple_of(64) {
            n += (b.words[w] & ((1 << (i % 64)) - 1)).count_ones() as usize;
        }
        n
    }

    /// The place of the n-th one, from 0.
    pub fn nth(&self, b: &Bits, n: usize) -> Option<u32> {
        if n >= self.total() {
            return None;
        }
        let block = self.0.partition_point(|x| *x as usize <= n) - 1;
        let mut left = n - self.0[block] as usize;
        for (i, w) in b.words.iter().enumerate().skip(block * 8) {
            let c = w.count_ones() as usize;
            if left < c {
                return Ones(*w).nth(left).map(|x| i as u32 * 64 + x);
            }
            left -= c;
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn against_a_plain_list() {
        let mut rng = fastrand::Rng::with_seed(1);
        for len in [0usize, 1, 63, 64, 65, 511, 512, 513, 5000] {
            for dense in [0.0, 0.02, 0.5, 1.0] {
                let list: Vec<bool> = (0..len).map(|_| rng.f64() < dense).collect();
                let mut b = Bits::default();
                list.iter().for_each(|x| b.push(*x));
                let ones: Vec<u32> = (0..len as u32).filter(|i| list[*i as usize]).collect();
                assert_eq!(b.iter().collect::<Vec<_>>(), ones);
                assert_eq!(b.count(), ones.len());
                let r = Ranks::new(&b);
                assert_eq!(r.total(), ones.len());
                for (n, i) in ones.iter().enumerate() {
                    assert_eq!((r.nth(&b, n), r.before(&b, *i)), (Some(*i), n));
                }
                assert_eq!(r.nth(&b, ones.len()), None);
                let mut f = b.clone();
                f.flip();
                assert_eq!(f.count(), len - ones.len());
                f.or(&b);
                assert_eq!(f, Bits::all(len));
            }
        }
        // A set that is a list at times, and bits at others.
        for len in [10usize, 700, 30_000] {
            let mut want = std::collections::BTreeSet::new();
            let mut s = Set::of(vec![], len);
            let mut was = s.clone();
            let (mut lists, mut many) = (0, 0);
            for n in 0..4000 {
                let (i, on) = (rng.u32(..len as u32), rng.usize(..4000) > n / 2);
                let new = if on { want.insert(i) } else { want.remove(&i) };
                assert_eq!(s.put(i, on, len), new);
                assert!(s.get(i) == on && s.count() == want.len());
                if matches!(s, Set::Few(_)) { lists += 1 } else { many += 1 }
                if n % 100 == 0 {
                    assert!(s.iter().eq(want.iter().copied()) && s.par().collect::<Vec<_>>().into_iter().eq(want.iter().copied()));
                    let mut b = Bits::none(len);
                    want.iter().for_each(|i| b.set(*i));
                    let other = Set::from(b);
                    assert!(s == other && other == s && other.bytes() <= (len / 8).max(260) + 8);
                    assert_eq!(s == was, s.iter().eq(was.iter()));
                    was = other;
                }
            }
            assert!(lists > 0 && (len < 700 || many > 0), "{len}: {lists} {many}");
        }
        assert_eq!(Set::from(Bits::none(5_000_000)).bytes(), 0);
        for _ in 0..500 {
            let (a, n) = (rng.usize(..300), rng.usize(..200));
            let mut b = Bits::none(600);
            set_run(b.words_mut(), 0, a, a + n);
            assert_eq!(b.iter().collect::<Vec<_>>(), (a as u32..(a + n) as u32).collect::<Vec<_>>());
        }
    }
}
