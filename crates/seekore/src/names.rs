//! Names, packed so that millions of them are searched in a few thousandths of a second.
//!
//! All names stand in one long text, folded (small letters, no accents) and with a 0 byte around each: a search for
//! `.png` at the end of a name is a search for `.png\0` in that text. One bit per byte says whether the letter was a
//! capital. Names that can't be put together again from these two, such as `Café`, are kept as they are, beside it.

use std::borrow::Cow;
use std::cmp::Ordering;
use umodo_formats::fold::{Exact, fold_into};

#[derive(Clone, Debug, Default)]
pub struct Names {
    /// `\0one\0two\0`
    pub(crate) text: Vec<u8>,
    /// Where each name starts in `text`; behind the last one stands where the next would.
    pub(crate) at: Vec<u32>,
    /// One bit for each byte of `text`: a capital.
    pub(crate) upper: Vec<u64>,
    /// The names that are also kept as they are, in rising order, and where they are in `raw`.
    pub(crate) odd: Vec<u32>,
    pub(crate) odd_at: Vec<u32>,
    pub(crate) raw: Vec<u8>,
}

impl Names {
    pub fn new() -> Names {
        Names { text: vec![0], at: vec![1], upper: vec![0], odd: vec![], odd_at: vec![0], raw: vec![] }
    }

    pub fn len(&self) -> usize {
        self.at.len() - 1
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// The folded name.
    #[inline]
    pub fn folded(&self, i: usize) -> &[u8] {
        &self.text[self.at[i] as usize..self.at[i + 1] as usize - 1]
    }

    pub fn folded_str(&self, i: usize) -> &str {
        std::str::from_utf8(self.folded(i)).unwrap_or("")
    }

    /// The name as it is on disk.
    pub fn exact(&self, i: usize) -> Cow<'_, [u8]> {
        if let Ok(k) = self.odd.binary_search(&(i as u32)) {
            return Cow::Borrowed(&self.raw[self.odd_at[k] as usize..self.odd_at[k + 1] as usize]);
        }
        let (a, b) = (self.at[i] as usize, self.at[i + 1] as usize - 1);
        let any = (a / 64..=b / 64).any(|w| {
            let mut x = self.upper[w];
            if w == a / 64 {
                x &= !0 << (a % 64);
            }
            if w == b / 64 {
                x &= (1u64 << (b % 64)) - 1;
            }
            x != 0
        });
        if !any {
            return Cow::Borrowed(&self.text[a..b]);
        }
        Cow::Owned((a..b).map(|p| if self.upper[p / 64] >> (p % 64) & 1 == 1 { self.text[p].to_ascii_uppercase() } else { self.text[p] }).collect())
    }

    /// The name as text; signs that no text can hold are shown as �.
    pub fn say(&self, i: usize) -> Cow<'_, str> {
        match self.exact(i) {
            Cow::Borrowed(b) => String::from_utf8_lossy(b),
            Cow::Owned(b) => Cow::Owned(String::from_utf8(b).unwrap_or_else(|e| String::from_utf8_lossy(e.as_bytes()).into_owned())),
        }
    }

    /// Adds a name behind the others.
    pub fn push(&mut self, name: &[u8]) {
        let from = self.text.len();
        let odd = if name.is_ascii() {
            self.text.extend(name.iter().map(u8::to_ascii_lowercase));
            // A 0 can't be in a name on any system. If a broken disk says otherwise, it mustn't split the text.
            if name.contains(&0) {
                self.text[from..].iter_mut().filter(|b| **b == 0).for_each(|b| *b = b'?');
                true
            } else {
                false
            }
        } else {
            let s = String::from_utf8_lossy(name);
            let mut f = String::with_capacity(name.len());
            fold_into(&s, Exact::default(), &mut f);
            let same = f.len() == name.len() && f.bytes().zip(name).all(|(a, b)| a == *b || a == b.to_ascii_lowercase());
            self.text.extend(f.bytes().map(|b| if b == 0 { b'?' } else { b }));
            !same || name.contains(&0)
        };
        self.upper.resize(self.text.len() / 64 + 1, 0);
        if odd {
            self.odd.push(self.len() as u32);
            self.raw.extend_from_slice(name);
            self.odd_at.push(self.raw.len() as u32);
        } else {
            for (k, b) in name.iter().enumerate() {
                if b.is_ascii_uppercase() {
                    let p = from + k;
                    self.upper[p / 64] |= 1 << (p % 64);
                }
            }
        }
        self.text.push(0);
        self.upper.resize(self.text.len() / 64 + 1, 0);
        self.at.push(self.text.len() as u32);
    }

    /// Adds a name of `o`, which is folded already.
    pub fn copy(&mut self, o: &Names, i: usize) {
        let from = self.text.len();
        let (a, b) = (o.at[i] as usize, o.at[i + 1] as usize);
        self.text.extend_from_slice(&o.text[a..b]);
        self.upper.resize(self.text.len() / 64 + 1, 0);
        for w in a / 64..=(b - 1) / 64 {
            for bit in crate::bits::Ones(o.upper[w]) {
                let p = w * 64 + bit as usize;
                if (a..b).contains(&p) {
                    let q = from + p - a;
                    self.upper[q / 64] |= 1 << (q % 64);
                }
            }
        }
        if !o.odd.is_empty()
            && let Ok(k) = o.odd.binary_search(&(i as u32))
        {
            self.odd.push(self.len() as u32);
            self.raw.extend_from_slice(&o.raw[o.odd_at[k] as usize..o.odd_at[k + 1] as usize]);
            self.odd_at.push(self.raw.len() as u32);
        }
        self.at.push(self.text.len() as u32);
    }

    /// With room for all of these.
    pub fn with_room(pieces: &[Names]) -> Names {
        let sum = |f: fn(&Names) -> usize| pieces.iter().map(f).sum::<usize>();
        let mut n = Names {
            text: Vec::with_capacity(sum(|p| p.text.len()) + 1),
            at: Vec::with_capacity(sum(|p| p.len()) + 1),
            upper: Vec::with_capacity(sum(|p| p.text.len()) / 64 + 2),
            odd: Vec::with_capacity(sum(|p| p.odd.len())),
            odd_at: Vec::with_capacity(sum(|p| p.odd.len()) + 1),
            raw: Vec::with_capacity(sum(|p| p.raw.len())),
        };
        n.text.push(0);
        n.at.push(1);
        n.upper.push(0);
        n.odd_at.push(0);
        n
    }

    /// Puts the names of `o` behind these.
    pub fn append(&mut self, o: &Names) {
        let (n, shift) = (self.len() as u32, self.text.len() as u32 - 1);
        self.text.extend_from_slice(&o.text[1..]);
        self.at.extend(o.at[1..].iter().map(|a| a + shift));
        self.odd.extend(o.odd.iter().map(|i| i + n));
        let raw = self.raw.len() as u32;
        self.odd_at.extend(o.odd_at[1..].iter().map(|a| a + raw));
        self.raw.extend_from_slice(&o.raw);
        // The bits move by any number of places.
        self.upper.resize(self.text.len() / 64 + 1, 0);
        let (w, b) = (shift as usize / 64, shift % 64);
        for (i, x) in o.upper.iter().enumerate().filter(|x| *x.1 != 0) {
            self.upper[w + i] |= x << b;
            if b != 0 && w + i + 1 < self.upper.len() {
                self.upper[w + i + 1] |= x >> (64 - b);
            }
        }
    }

    /// The name that the byte `p` of the text belongs to, looking on from the name `from`.
    #[inline]
    pub fn of(&self, p: u32, from: usize) -> usize {
        // The next hit is mostly near: double the step until it is passed.
        let mut step = 1;
        let mut a = from;
        while a + step < self.at.len() && self.at[a + step] <= p {
            a += step;
            step *= 2;
        }
        let b = (a + step).min(self.at.len());
        a + self.at[a..b].partition_point(|x| *x <= p) - 1
    }

    pub fn bytes(&self) -> usize {
        self.text.capacity() + self.at.capacity() * 4 + self.upper.capacity() * 8 + self.odd.capacity() * 4 + self.odd_at.capacity() * 4 + self.raw.capacity()
    }
}

/// The order that names are shown in: capitals and accents don't count, and numbers count by their size, so `file2`
/// stands before `file10`. The name itself decides between those that are the same otherwise.
pub fn order(a: (&[u8], &[u8]), b: (&[u8], &[u8])) -> Ordering {
    natural(a.0, b.0).then_with(|| a.1.cmp(b.1))
}

pub fn natural(a: &[u8], b: &[u8]) -> Ordering {
    let (mut x, mut y) = (Natural::new(a), Natural::new(b));
    loop {
        match (x.next(), y.next()) {
            (None, None) => return Ordering::Equal,
            (p, q) if p == q => {}
            (p, q) => return p.cmp(&q),
        }
    }
}

/// The first 16 bytes that names are compared by, as one number: most comparisons need no more.
pub fn sort_key(folded: &[u8]) -> u128 {
    let mut k = [0u8; 16];
    for (p, b) in k.iter_mut().zip(Natural::new(folded)) {
        *p = b;
    }
    u128::from_be_bytes(k)
}

/// The bytes of a name with every number written so that larger ones come later: how long it is, then its digits.
struct Natural<'a> {
    s: &'a [u8],
    at: usize,
    /// Digits that are still to come, and a byte before them.
    digits: usize,
    then: Option<u8>,
}

impl<'a> Natural<'a> {
    fn new(s: &'a [u8]) -> Self {
        Natural { s, at: 0, digits: 0, then: None }
    }
}

impl Iterator for Natural<'_> {
    type Item = u8;
    #[inline]
    fn next(&mut self) -> Option<u8> {
        if let Some(b) = self.then.take() {
            return Some(b);
        }
        let b = *self.s.get(self.at)?;
        if self.digits > 0 {
            self.digits -= 1;
            self.at += 1;
            return Some(b);
        }
        if !b.is_ascii_digit() {
            self.at += 1;
            return Some(b);
        }
        while self.s.get(self.at) == Some(&b'0') {
            self.at += 1;
        }
        self.digits = self.s[self.at..].iter().take_while(|c| c.is_ascii_digit()).count();
        if self.digits >= 9 {
            self.then = Some((self.digits - 9).min(255) as u8);
        }
        Some(b'0' + self.digits.min(9) as u8)
    }
}

/// Text in UTF-16, as Windows has it, as bytes: UTF-8, where a half of a pair that stands alone becomes three bytes of
/// its own (WTF-8), so that every name can be turned back.
pub fn from_wide(w: impl Iterator<Item = u16>, out: &mut Vec<u8>) {
    for c in char::decode_utf16(w) {
        match c {
            Ok(c) if c.is_ascii() => out.push(c as u8),
            Ok(c) => out.extend_from_slice(c.encode_utf8(&mut [0; 4]).as_bytes()),
            Err(e) => {
                let u = e.unpaired_surrogate();
                out.extend_from_slice(&[0xE0 | (u >> 12) as u8, 0x80 | (u >> 6 & 0x3F) as u8, 0x80 | (u & 0x3F) as u8]);
            }
        }
    }
}

/// And back.
pub fn to_wide(b: &[u8]) -> Vec<u16> {
    let mut out = Vec::with_capacity(b.len());
    let mut rest = b;
    while !rest.is_empty() {
        let (good, bad) = match std::str::from_utf8(rest) {
            Ok(s) => (s, &rest[rest.len()..]),
            Err(e) => (std::str::from_utf8(&rest[..e.valid_up_to()]).unwrap_or(""), &rest[e.valid_up_to()..]),
        };
        out.extend(good.encode_utf16());
        rest = match bad {
            [a, b, c, more @ ..] if *a == 0xED => {
                out.push((*a as u16 & 0xF) << 12 | (*b as u16 & 0x3F) << 6 | (*c as u16 & 0x3F));
                more
            }
            [_, more @ ..] => {
                out.push(0xFFFD);
                more
            }
            [] => bad,
        };
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_come_back() {
        let list: Vec<Vec<u8>> =
            ["a", "README.md", "", "Café.TXT", "日本語.PNG", "Straße", "ЙОД", "йод", "with space.Txt", "\u{1F600}.Doc", "Ａ１", "x\u{301}"]
                .iter()
                .map(|s| s.as_bytes().to_vec())
                .chain([vec![0xff, b'A', 0xfe], vec![0xED, 0xA0, 0x80, b'Z'], vec![b'a', 0, b'B']])
                .collect();
        let mut rng = fastrand::Rng::with_seed(4);
        for round in 0..200 {
            let (mut n, mut all) = (Names::new(), vec![]);
            let mut other = Names::new();
            for _ in 0..rng.usize(0..40) {
                let x = rng.choice(&list).unwrap().clone();
                n.push(&x);
                all.push(x);
            }
            for _ in 0..rng.usize(0..40) {
                let x = rng.choice(&list).unwrap().clone();
                other.push(&x);
                all.push(x);
            }
            n.append(&other);
            assert_eq!(n.len(), all.len());
            let mut copy = Names::new();
            (0..n.len()).for_each(|i| copy.copy(&n, i));
            assert_eq!((&copy.text, &copy.at, &copy.upper, &copy.odd, &copy.raw), (&n.text, &n.at, &n.upper, &n.odd, &n.raw));
            for (i, x) in all.iter().enumerate() {
                assert_eq!(n.exact(i).as_ref(), x.as_slice(), "round {round}");
                assert!(!n.folded(i).contains(&0));
                for p in n.at[i]..n.at[i + 1] {
                    assert_eq!(n.of(p, rng.usize(..=i)), i);
                }
            }
        }
        let mut n = Names::new();
        n.push("Café.TXT".as_bytes());
        n.push("日本語.PNG".as_bytes());
        assert_eq!((n.folded_str(0), n.folded_str(1), n.odd.len()), ("cafe.txt", "日本語.png", 1));
    }

    #[test]
    fn numbers_by_their_size() {
        let mut v = vec![
            "img12.png",
            "img2.png",
            "IMG1.png",
            "img010.png",
            "img",
            "a",
            "img1",
            "10",
            "9",
            "09a",
            "x-1",
            "x1",
            "x.1",
            "v1.10",
            "v1.9",
            "123456789012",
            "99999999999",
            "1000000000",
            "999999999",
        ];
        v.sort_by(|a, b| natural(a.to_lowercase().as_bytes(), b.to_lowercase().as_bytes()));
        assert_eq!(
            v,
            [
                "9",
                "09a",
                "10",
                "999999999",
                "1000000000",
                "99999999999",
                "123456789012",
                "a",
                "img",
                "img1",
                "IMG1.png",
                "img2.png",
                "img010.png",
                "img12.png",
                "v1.9",
                "v1.10",
                "x-1",
                "x.1",
                "x1"
            ]
        );
        // It is the same order as that of the search.
        let mut rng = fastrand::Rng::with_seed(9);
        let word = |rng: &mut fastrand::Rng| -> String {
            (0..rng.usize(0..9)).map(|_| *rng.choice(&['0', '1', '9', '2', 'a', 'b', '.', '~', '-']).unwrap()).collect()
        };
        for _ in 0..50_000 {
            let (a, b) = (word(&mut rng), word(&mut rng));
            let o = natural(a.as_bytes(), b.as_bytes());
            assert_eq!(o, umodo_formats::query::natural(&a, &b), "{a} {b}");
            let k = sort_key(a.as_bytes()).cmp(&sort_key(b.as_bytes()));
            assert!(k == o || k.is_eq(), "{a} {b}");
        }
    }

    #[test]
    fn windows_names() {
        for w in [vec![0x41, 0xD83D, 0xDE00, 0x62], vec![0xD800], vec![0xDC00, 0xD800, 0x41], vec![0xE9]] {
            let mut b = vec![];
            from_wide(w.iter().copied(), &mut b);
            assert_eq!(to_wide(&b), w);
        }
    }
}
