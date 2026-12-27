//! Sets of entries: one bit for each.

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
            && let Some(w) = self.words.last_mut() {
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
        for _ in 0..500 {
            let (a, n) = (rng.usize(..300), rng.usize(..200));
            let mut b = Bits::none(600);
            set_run(b.words_mut(), 0, a, a + n);
            assert_eq!(b.iter().collect::<Vec<_>>(), (a as u32..(a + n) as u32).collect::<Vec<_>>());
        }
    }
}
