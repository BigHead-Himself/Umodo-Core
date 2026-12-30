//! New ids, made by chance.

use std::hash::{BuildHasher, Hasher, RandomState};

fn chance() -> u64 {
    // Each of these starts from chance that the system gave.
    RandomState::new().build_hasher().finish()
}

/// An id for a thing in a file, like "k3f9x": small letters and digits, so many that two devices that add things to the same
/// file don't come up with the same one. `count`: how many things it has already.
pub fn short(count: usize, taken: impl Fn(&str) -> bool) -> String {
    spell(count, taken, chance)
}

/// The same, but always the same one for the same text. For things that were written by hand without an id: whoever reads
/// them calls them the same.
pub fn of(text: &str, count: usize, taken: impl Fn(&str) -> bool) -> String {
    let mut n = text.bytes().fold(0xcbf2_9ce4_8422_2325u64, |n, b| (n ^ b as u64).wrapping_mul(0x0100_0000_01b3));
    spell(count, taken, move || {
        // (splitmix64)
        n = n.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let x = (n ^ (n >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        let x = (x ^ (x >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        x ^ (x >> 31)
    })
}

fn spell(count: usize, taken: impl Fn(&str) -> bool, mut chance: impl FnMut() -> u64) -> String {
    const ALL: &[u8] = b"abcdefghijklmnopqrstuvwxyz0123456789";
    // If both add as many again as there are, that goes wrong once in ten thousand times.
    let need = 1e4 * (count as f64 + 50.0).powi(2);
    let long = (5..12).find(|n| 36f64.powi(*n) > need).unwrap_or(12);
    loop {
        let (mut n, mut id) = (chance(), String::new());
        for i in 0..long {
            // It starts with a letter, so that nothing takes it for a number.
            let from = if i == 0 { 26 } else { 36 };
            id.push(ALL[(n % from) as usize] as char);
            n /= from;
        }
        if !taken(&id) {
            return id;
        }
    }
}

/// An id that nothing else in the world has, like that of a space or an item: a UUID of version 7, so newer ones are larger.
pub fn long() -> String {
    let (a, b) = (chance(), chance());
    let ms = crate::time::now() as u64 / 1000;
    let h = format!("{:012x}7{:03x}{:016x}", ms & 0xffff_ffff_ffff, a & 0xfff, b >> 2 | 1 << 63);
    format!("{}-{}-{}-{}-{}", &h[..8], &h[8..12], &h[12..16], &h[16..20], &h[20..])
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn new_ones() {
        let mut have = HashSet::new();
        for n in 0..20_000 {
            let id = short(n, |x| have.contains(x));
            assert!(id.len() >= 5 && id.as_bytes()[0].is_ascii_lowercase() && id.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit()), "{id}");
            assert!(have.insert(id));
        }
        assert_eq!((short(0, |_| false).len(), short(100, |_| false).len(), short(20_000, |_| false).len()), (5, 6, 9));
        // All letters come up at every place.
        for i in 0..5 {
            let at: HashSet<u8> = have.iter().map(|x| x.as_bytes()[i]).collect();
            assert_eq!(at.len(), if i == 0 { 26 } else { 36 }, "place {i}");
        }
        let ids: HashSet<String> = (0..1000).map(|_| long()).collect();
        assert_eq!(ids.len(), 1000);
        for id in ids {
            assert_eq!((id.len(), &id[14..15]), (36, "7"), "{id}");
            assert!("89ab".contains(&id[19..20]), "{id}");
        }
    }
}
